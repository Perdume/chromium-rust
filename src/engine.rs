use crate::blink::{images::Images, tree};
use crate::network::Resources;
use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::BaseDocument;
use blitz_dom::{DocumentConfig, NodeId};
use blitz_html::HtmlProvider;
use blitz_traits::shell::Viewport;
use parley::{
    FontContext,
    fontique::{Blob, GenericFamily},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

// Read font files through Fontique's Rust parser, without a native fontconfig library.
pub fn fonts() -> FontContext {
    let mut fonts = FontContext::new();
    let c = &mut fonts.collection;
    for path in [
        "truetype/liberation2/LiberationSans-Regular.ttf",
        "truetype/liberation2/LiberationSans-Bold.ttf",
        "truetype/liberation/LiberationSans-Regular.ttf",
        "truetype/liberation/LiberationSans-Bold.ttf",
        "truetype/dejavu/DejaVuSans.ttf",
        "truetype/dejavu/DejaVuSans-Bold.ttf",
        "truetype/dejavu/DejaVuSansMono.ttf",
        "truetype/dejavu/DejaVuSerif.ttf",
        "truetype/dejavu/DejaVuSerif-Bold.ttf",
        "opentype/noto/NotoSansCJK-Regular.ttc",
        "opentype/noto/NotoSansCJK-Bold.ttc",
        "truetype/nanum/NanumGothic.ttf",
        "truetype/noto/NotoSans-Regular.ttf",
    ] {
        if let Ok(data) = std::fs::read(format!("/usr/share/fonts/{path}")) {
            c.register_fonts(Blob::new(Arc::new(data)), None);
        }
    }
    for (generic, primary) in [
        (GenericFamily::Serif, "DejaVu Serif"),
        (GenericFamily::SansSerif, "Liberation Sans"),
        (GenericFamily::SystemUi, "Liberation Sans"),
        (GenericFamily::Monospace, "DejaVu Sans Mono"),
    ] {
        let ids: Vec<_> = [
            primary,
            "DejaVu Sans",
            "Noto Sans CJK KR",
            "NanumGothic",
            "Noto Sans",
        ]
        .into_iter()
        .filter_map(|s| c.family_id(s))
        .collect();
        c.set_generic_families(generic, ids.into_iter());
    }
    fonts
}

pub struct Page {
    clock_origin: Instant,
    pub doc: BaseDocument,
    pub images: Images,
    pub(crate) fonts: crate::script::fonts::DocumentFonts,
    pub title: String,
    pub internal: bool,
    pub doctype: Option<String>,
    pub scripts: crate::script::Mode,
    pub worker: Option<crate::script::Worker>,
    pub(crate) queue: crate::blink::loader::Queue,
}
impl Page {
    pub fn parse(
        source: &str,
        url: &str,
        fonts: &FontContext,
        net: Option<Arc<Resources>>,
        scripts: crate::script::Mode,
        viewport: Viewport,
        policy: crate::network::Policy,
    ) -> Self {
        let internal = net.is_none();
        let net = net.map(|n| n.for_document(url, scripts != crate::script::Mode::Disabled));
        // Share between this document's layout and script bridge only.
        let mut fonts = fonts.clone();
        fonts.collection.make_shared();
        let page_fonts = crate::script::fonts::DocumentFonts::new(fonts.collection.clone());
        let cfg = DocumentConfig {
            viewport: Some(viewport),
            base_url: Some(url.into()),
            font_ctx: Some(fonts),
            net_provider: net
                .clone()
                .map(|n| n as Arc<dyn blitz_traits::net::NetProvider>),
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            ..Default::default()
        };
        let mut doc = BaseDocument::new(cfg);
        let mut queue = crate::blink::loader::Queue::default();
        let doctype = if internal {
            blitz_html::DocumentHtmlParser::parse_into_mutator(&mut doc.mutate(), source);
            None
        } else {
            if scripts == crate::script::Mode::Disabled {
                tree::parse(&mut doc, source, false)
            } else {
                queue = crate::blink::loader::Queue::new(&doc, source, url, net.clone().unwrap());
                queue.policy = policy;
                None
            }
        };
        let mut images = Images::new(net.clone());
        images.update(&mut doc);
        let title = doc
            .find_title_node()
            .map(|n| crate::blink::title(&n.text_content()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| url.to_string());
        let mut page = Self {
            clock_origin: Instant::now(),
            doc,
            images,
            title,
            internal,
            doctype,
            scripts,
            fonts: page_fonts,
            worker: None,
            queue,
        };
        if !internal
            && scripts == crate::script::Mode::Disabled
            && page
                .doc
                .query_selector("template[shadowrootmode]")
                .ok()
                .flatten()
                .is_some()
            && let Err(e) = crate::script::attach(&mut page)
        {
            eprintln!("Declarative shadow DOM: {e}");
        }
        if page.queue.can_advance() {
            page.poll_scripts();
        }
        page
    }
    // PageAnimator updates style and paint against one monotonic document
    // timestamp. A second layout flush at the same time does not tick it.
    pub fn advance_frame(&mut self, elapsed: Duration) {
        let next = self.doc.time_origin() + elapsed;
        if next > self.doc.frame_time() {
            self.doc.set_frame_time(next);
        }
    }
    pub fn animation_delay(&self) -> Option<Duration> {
        if !self.doc.needs_css_frame() {
            return None;
        }
        let frame = self.doc.frame_time() - self.doc.time_origin();
        let interval = Duration::from_micros(1_000_000 / 60);
        Some((frame + interval).saturating_sub(self.clock_origin.elapsed()))
    }
    pub fn poll_animation(&mut self) -> bool {
        let due = self.animation_delay().is_some_and(|delay| delay.is_zero());
        // Advance the idle timeline too, so an animation added by a later
        // event starts at that event's frame, not at navigation time.
        if due || !self.doc.needs_css_frame() {
            self.advance_frame(self.clock_origin.elapsed());
        }
        if due && self.worker.is_some() {
            self.resolve();
        }
        due
    }
    pub fn poll_tab(&mut self, visible: bool) -> bool {
        use crate::script::Mode;
        let mode = match (self.scripts, visible) {
            (Mode::Live, false) => Mode::Background,
            (Mode::Background, true) => Mode::Live,
            _ => return self.poll_scripts(),
        };
        self.scripts = mode;
        if self.worker.is_some() {
            crate::script::evaluate(self, Vec::new(), None);
        }
        self.poll_scripts();
        true
    }
    pub fn disable_scripts(&mut self) {
        // Preserve parser state but never start another realm with fresh
        // resource limits after the worker has failed.
        self.worker = None;
        self.scripts = crate::script::Mode::Disabled;
        self.queue.disable();
    }
    pub fn module_pending(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(crate::script::Worker::waiting)
    }
    pub fn poll_scripts(&mut self) -> bool {
        self.images.apply(&mut self.doc);
        if self.doc.has_pending_critical_resources() {
            self.doc.handle_messages();
        }
        let mut changed = false;
        if self.module_pending() {
            changed = crate::script::resume_module(self);
            if self.module_pending() {
                return changed;
            }
        }
        if crate::script::fetching(self) {
            changed |= crate::script::resume_fetch(self).unwrap_or_else(|e| {
                self.disable_scripts();
                eprintln!("JavaScript: {e}");
                false
            });
            if self.module_pending() {
                return changed;
            }
        }
        loop {
            let had_title = self.doc.find_title_node().is_some();
            let mut order = std::collections::HashMap::new();
            let parsed = self
                .queue
                .advance(&mut self.doc, &mut self.doctype, &mut order);
            let mut title_changed = false;
            if parsed {
                changed = true;
                self.images.update(&mut self.doc);
                if !had_title && let Some(node) = self.doc.find_title_node() {
                    self.title = crate::blink::title(&node.text_content());
                    title_changed = true;
                }
            }
            let styles_ready = !self.doc.has_pending_critical_resources()
                && !self.queue.sheets().is_some_and(|s| s.blocking(&self.doc));
            let batch = self.queue.drain_ready(!self.images.pending(), styles_ready);
            if !batch.is_empty()
                || parsed && self.worker.is_some()
                || self.queue.sheets().is_some_and(|s| s.changed()) && styles_ready
            {
                if parsed {
                    crate::script::parsed(self, batch, title_changed, order);
                } else {
                    crate::script::evaluate(self, batch, None);
                }
                changed = true;
            }
            if self.module_pending() || !self.queue.can_advance() {
                break;
            }
        }
        if changed {
            return true;
        }
        if matches!(
            self.scripts,
            crate::script::Mode::Live | crate::script::Mode::Background
        ) && self
            .worker
            .as_ref()
            .and_then(|w| w.delay())
            .is_some_and(|d| d.is_zero())
        {
            return crate::script::pump(self, 0).unwrap_or_else(|e| {
                self.disable_scripts();
                eprintln!("JavaScript: {e}");
                false
            });
        }
        false
    }
    pub fn resolve(&mut self) {
        let incremental = self.doc.incremental_layout();
        let layout = self.fonts.invalidate(&mut self.doc);
        if layout {
            self.doc.set_incremental_layout(false);
        }
        self.images.resolve(&mut self.doc);
        if layout {
            self.doc.set_incremental_layout(incremental);
        }
        if crate::script::dispatch_live_effects(self) {
            self.images.resolve(&mut self.doc);
        }
        if self.worker.is_some()
            && !self.module_pending()
            && let Some(usage) = self.fonts.usage(&self.doc)
        {
            crate::script::request_fonts(self, usage);
        }
    }
    pub fn render(&mut self, w: u32, h: u32, zoom: f32) -> Vec<u8> {
        let mut viewport = Viewport::new(w, h, self.doc.viewport().hidpi_scale, Default::default());
        viewport.zoom = zoom;
        if self.doc.viewport() != &viewport {
            self.doc.set_viewport(viewport);
            self.images.update(&mut self.doc);
            if self.worker.is_some() {
                crate::script::evaluate(self, Vec::new(), None);
            }
        }
        self.resolve();
        let mut buffer = Vec::new();
        VelloCpuImageRenderer::new(w, h).render_to_vec(
            |scene| {
                blitz_paint::paint_scene(scene, &mut self.doc, 1., w, h, (0, 0), &|id| {
                    self.images.density(id)
                });
            },
            &mut buffer,
        );
        for pixel in buffer.as_chunks_mut::<4>().0 {
            *pixel = crate::skia::src_over(*pixel, [255; 4]);
        }
        buffer
    }
    pub fn text(&self) -> String {
        let mut visible = String::new();
        let mut stack: Vec<_> = self
            .doc
            .find_body_node()
            .map(|n| n.id)
            .into_iter()
            .collect();
        while let Some(id) = stack.pop() {
            let Some(node) = self.doc.get_node(id) else {
                continue;
            };
            if node.element_data().is_some_and(|el| {
                matches!(
                    &*el.name.local,
                    "script" | "style" | "template" | "noscript"
                )
            }) {
                continue;
            }
            if node.is_text_node() {
                let text = node.text_content();
                if !text.trim().is_empty() {
                    visible.push_str(text.trim());
                    visible.push(' ');
                }
            } else {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        visible
    }
    fn form_url(&self, mut id: NodeId) -> Option<String> {
        loop {
            let node = self.doc.get_node(id)?;
            if let Some(el) = node.element_data()
                && &*el.name.local == "form"
            {
                let method = el
                    .attr(web_atoms::LocalName::from("method"))
                    .unwrap_or("get");
                if !method.eq_ignore_ascii_case("get") {
                    return None;
                }
                let action = el.attr(web_atoms::LocalName::from("action")).unwrap_or("");
                let mut url = self.doc.base_url().join(action).ok()?;
                if !matches!(url.scheme(), "http" | "https") {
                    return None;
                }
                url.set_query(None);
                for field in self.doc.construct_form_entry_list(id, None).iter() {
                    url.query_pairs_mut()
                        .append_pair(&field.name, field.value.as_ref());
                }
                return Some(url.into());
            }
            id = node.parent?;
        }
    }
    pub fn input_key(&mut self, k: xkeysym::Keysym, ctrl: bool) -> Option<String> {
        use xkeysym::Keysym as K;
        let id = self.doc.get_focussed_node_id()?;
        if k == K::Return || k == K::KP_Enter {
            if self.worker.is_some() {
                return crate::script::control_input(self, id, None);
            }
            return self.form_url(id);
        }
        let editing = matches!(k, K::BackSpace | K::Delete)
            || (!(ctrl && k == K::a) && k.key_char().is_some_and(|c| !c.is_control()));
        self.doc.with_text_input(id, |mut driver| match k {
            K::a if ctrl => driver.select_all(),
            K::Left => driver.move_left(),
            K::Right => driver.move_right(),
            K::BackSpace => driver.backdelete(),
            K::Delete => driver.delete(),
            _ => {
                if let Some(c) = k.key_char()
                    && !c.is_control()
                {
                    driver.insert_or_replace_selection(&c.to_string())
                }
            }
        });
        if editing
            && self.worker.is_some()
            && let Some(text) = self
                .doc
                .get_node(id)
                .and_then(|node| node.element_data())
                .and_then(|el| el.text_input_data())
                .map(|data| data.editor.raw_text().to_string())
        {
            crate::script::control_input(self, id, Some(text));
        }
        None
    }
    pub fn click(&mut self, x: f32, y: f32) -> Option<String> {
        self.doc.clear_focus();
        let scale = self.doc.viewport().scale();
        let hit = self.doc.element_from_point(x / scale, y / scale)?;
        let mut path = Vec::new();
        let mut next = Some(hit);
        let mut listens = false;
        while let Some(id) = next {
            let node = self.doc.get_node(id)?;
            next = node.parent;
            if let Some(el) = node.element_data() {
                if matches!(&*el.name.local, "button" | "input" | "textarea" | "select")
                    && el.has_attr(web_atoms::LocalName::from("disabled"))
                {
                    return None;
                }
                listens |= self.worker.as_ref().map_or_else(
                    || el.has_attr(web_atoms::LocalName::from("onclick")),
                    |w| w.listens(id),
                );
                path.push(id);
            }
        }
        // Deliver once to the hit element, even when only an ancestor listens.
        // The worker returns false for preventDefault or an inline return false.
        if listens
            && self.scripts != crate::script::Mode::Disabled
            && !crate::script::evaluate(self, Vec::new(), Some(*path.first()?))
        {
            return None;
        }
        if listens && let Some(url) = self.worker.as_mut().and_then(|w| w.take_form_get()) {
            return Some(url);
        }
        for id in path {
            if let Some(el) = self.doc.get_node(id).and_then(|n| n.element_data()) {
                if self.internal
                    && let Some(action) = el.attr(web_atoms::LocalName::from("data-action"))
                {
                    return Some(action.to_string());
                }
                if el.text_input_data().is_some()
                    && !el.has_attr(web_atoms::LocalName::from("disabled"))
                    && !el.has_attr(web_atoms::LocalName::from("readonly"))
                {
                    self.doc.set_focus_to(id);
                    self.doc.with_text_input(id, |mut d| d.move_to_text_end());
                    return None;
                }
                if matches!(&*el.name.local, "button" | "input")
                    && el
                        .attr(web_atoms::LocalName::from("type"))
                        .unwrap_or("submit")
                        == "submit"
                {
                    // A live worker has already checked validity, cancellation
                    // and the formdata handler. Do not submit the stale DOM.
                    return if self.worker.is_some() {
                        None
                    } else {
                        self.form_url(id)
                    };
                }
                if &*el.name.local == "a"
                    && let Some(href) = el.attr(web_atoms::LocalName::from("href"))
                {
                    let dest = self.doc.base_url().join(href).ok()?;
                    if matches!(dest.scheme(), "http" | "https") {
                        return Some(dest.into());
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shadow_page(html: &str, mode: crate::script::Mode) -> Page {
        Page::parse(
            html,
            "https://example.test/component",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            mode,
            Viewport::new(360, 300, 1., Default::default()),
            Default::default(),
        )
    }

    fn shadow_colors(page: &mut Page, width: u32, samples: &[(usize, [u8; 3])]) {
        let pixels = page.render(width, 300, 1.);
        for &(y, want) in samples {
            let at = (10 + width as usize * y) * 4;
            assert_eq!(pixels[at..at + 3], want, "at y={y} with width={width}");
        }
    }

    #[test]
    #[ignore = "run with upstream/compare-effect-events.sh"]
    fn blink_effect_event_times() {
        let path = std::env::var("BLINK_EFFECT_VECTORS").unwrap();
        let input = std::fs::read_to_string(path).unwrap();
        let mut cases = 0;
        for line in input.lines() {
            let cols: Vec<_> = line.split_whitespace().collect();
            let [delay, duration, count, expected] = cols[..] else {
                panic!("invalid timing vector")
            };
            let html = format!(
                r#"<!doctype html><style>
@keyframes slide{{from{{margin-left:0}}to{{margin-left:100px}}}}
div{{width:40px;animation:slide {duration}s linear {delay}s {count} both;transition:width {duration}s linear {delay}s}}
</style><div></div>
<script>
const box=document.querySelector('div'),a=[],t=[];
function record(e){{
  (e instanceof AnimationEvent ? a : t).push(e.elapsedTime);
  document.title=a.join(',')+'/'+t.join(',');
}}
for(const type of ['animationstart','animationiteration','animationend','transitionrun','transitionstart','transitionend'])
  box.addEventListener(type,record);
getComputedStyle(box).width;box.style.width='80px';
</script>"#
            );
            let mut page = shadow_page(&html, crate::script::Mode::Virtual);
            crate::script::pump(&mut page, 2000).unwrap();
            assert_eq!(page.title, expected, "{line}");
            cases += 1;
        }
        assert_eq!(cases, 36);
    }

    #[test]
    fn animation_dispatch_is_trusted_and_keeps_identity_across_frames() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>@keyframes step{from{width:10px}to{width:20px}}div{animation:step .125s 2 linear both}</style>
<div onanimationstart="record(event)"></div>
<script>
const el=document.querySelector('div'),anim=el.getAnimations()[0],log=[];
function record(e){
 if(!e.isTrusted||!e.bubbles||!e.cancelable||e.composed||e.target!==el||e.animation!==anim||
    !(anim instanceof Animation)||!(anim instanceof CSSAnimation)||anim.animationName!=='step')throw Error('dispatch');
 log.push(e.type+'/'+e.elapsedTime);document.title=log.join(' ');
}
document.onanimationiteration=record;
window.addEventListener('animationend',record);
requestAnimationFrame(()=>{log.push('frame')});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(
            page.title,
            "animationstart/0 frame animationiteration/0.125 animationend/0.25"
        );
    }

    #[test]
    fn animation_cancel_at_timer_before_a_later_frame() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>@keyframes blink{to{opacity:0}}div{animation:blink 2s linear infinite}</style><div></div>
<script>
const el=document.querySelector('div'),anim=el.getAnimations()[0];
el.onanimationcancel=e=>document.title=[e.type,e.elapsedTime,e.animation===anim,e.animation.playState,el.getAnimations().length].join('/');
setTimeout(()=>el.style.animation='none',250);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(page.title, "animationcancel/0.25/true/idle/0");
    }

    #[test]
    fn animation_retained_handle_finishes_without_event_listeners() {
        let mut page = shadow_page(
            r#"<!doctype html><style>@keyframes fade{to{opacity:0}}div{animation:fade .25s both}</style>
<div></div><script>
const el=document.querySelector('div'),effect=el.getAnimations()[0];
document.title=effect.playState;
setTimeout(()=>document.title+='/'+effect.playState+'/'+(effect===el.getAnimations()[0]),500)
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(page.title, "running/finished/true");
    }

    #[test]
    fn animation_live_handler_repaints_without_virtual_time() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
body{margin:0}@keyframes slide{to{margin-left:100px}}
div{animation:slide .25s linear;background:red;height:40px}
</style><div></div><script>
const box=document.querySelector('div');
box.onanimationstart=()=>document.title='started';
box.onanimationend=()=>{box.style.backgroundColor='green';document.title='finished'};
</script>"#,
            crate::script::Mode::Live,
        );
        page.resolve();
        assert_eq!(page.title, "started");
        page.advance_frame(Duration::from_millis(300));
        shadow_colors(&mut page, 360, &[(10, [0, 128, 0])]);
        assert_eq!(page.title, "finished");
    }

    #[test]
    #[ignore = "run with upstream/compare-playback.sh"]
    fn blink_playback_times() {
        let path = std::env::var("BLINK_PLAYBACK_VECTORS").unwrap();
        let input = std::fs::read_to_string(path).unwrap();
        let mut count = 0;
        for row in input.lines() {
            let cols: Vec<_> = row.split_whitespace().collect();
            let [now, time, start, current] = cols[..] else {
                panic!("invalid timing vector")
            };
            let html = format!(
                r#"<!doctype html>
<style>@keyframes drift{{to{{opacity:0}}}}div{{animation:drift 20s linear both}}</style>
<div></div><script>
const a=document.querySelector('div').getAnimations()[0];
setTimeout(()=>{{
 a.currentTime={time};const start=a.startTime;
 a.startTime={time};document.title=[start,a.currentTime].join('/');
}},{now})
</script>"#
            );
            let mut page = shadow_page(&html, crate::script::Mode::Virtual);
            crate::script::pump(&mut page, now.parse().unwrap()).unwrap();
            assert_eq!(page.title, format!("{start}/{current}"), "{row}");
            count += 1;
        }
        assert_eq!(count, 36);
    }

    #[test]
    fn animation_keyframe_effect_retimes_the_same_rendered_object() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}div{width:20px;height:20px;background:green}</style><div></div><script>
const el=document.querySelector('div');
const key=new KeyframeEffect(el,[{marginLeft:'0px'},{marginLeft:'200px'}],{duration:1000,fill:'both'});
const a=new Animation(key,document.timeline);
const out=[a.effect===key,key.target===el,key instanceof AnimationEffect,a.playState,key.getComputedTiming().localTime];
a.play();a.pause();a.currentTime=500;
out.push(a.playState,a.effect===key,key.getComputedTiming().progress,getComputedStyle(el).marginLeft);
key.updateTiming({duration:2000});
out.push(a.currentTime,key.getComputedTiming().progress,getComputedStyle(el).marginLeft);
document.title=JSON.stringify(out)
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            r#"[true,true,true,"idle",null,"paused",true,0.5,"100px",500,0.25,"50px"]"#
        );
        let image = page.render(360, 300, 1.);
        let at = (3600 + 50) * 4;
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(image[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_computed_timing_matches_css_effect_and_transition_styles() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
@keyframes slide{from{margin-left:0}to{margin-left:200px}}
div{animation:slide 1s 100ms linear alternate 3 both}
span{margin-left:0px;transition:margin-left 1s ease-in 100ms}
</style><div></div><span></span><script>
const rows=[];
function read(a,t){
    a.pause();a.currentTime=t;
    const k=a.effect,c=k.getComputedTiming();
    const x=parseFloat(getComputedStyle(k.target).marginLeft);
    rows.push([k.target.tagName,k===a.effect,c.delay,c.activeDuration,c.endTime,c.localTime,
               c.currentIteration,+c.progress.toFixed(4),c.fill,c.direction,c.easing,
               Math.abs(c.progress*200-x)<0.01]);
}
const a=document.querySelector('div').getAnimations()[0];
read(a,1350);read(a,200);
const sp=document.querySelector('span');
getComputedStyle(sp).marginLeft;sp.style.marginLeft='200px';
read(sp.getAnimations()[0],600);
document.title=JSON.stringify(rows);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            concat!(
                r#"[["DIV",true,100,3000,3100,1350,1,0.75,"both","alternate","linear",true],"#,
                r#"["DIV",true,100,3000,3100,200,0,0.1,"both","alternate","linear",true],"#,
                r#"["SPAN",true,100,1000,1100,600,0,0.3154,"backwards","normal","ease-in",true]]"#
            )
        );
    }

    #[test]
    fn animation_empty_effect_wakes_finished_after_pause_and_resume() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const el=document.querySelector('div'),a=el.animate(null, {duration:100,delay:20,iterations:2,fill:'both'}),out=[];
a.finished.then(()=>{out.push(a.currentTime,a.playState,a.effect.getComputedTiming().progress);document.title=out.join('/')});
setTimeout(()=>{a.pause();out.push(a.currentTime)},50);
setTimeout(()=>{out.push(a.currentTime);a.play()},150);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 319).unwrap();
        assert_ne!(page.title, "50/50/220/finished/1");
        crate::script::pump(&mut page, 320).unwrap();
        assert_eq!(page.title, "50/50/220/finished/1");
    }

    #[test]
    fn css_numeric_units_convert_preserve_precision_and_reject_invalid_values() {
        let mut page = shadow_page(
            r#"<!doctype html><body><script>
const log=[],n=CSSNumericValue.parse("1.23456789s");
log.push(n instanceof CSSUnitValue,n instanceof CSSNumericValue,n instanceof CSSStyleValue,
  n.value,n.type().time,n.to("ms").value.toFixed(5),CSS.ms(125).to("s").value,
  String(CSS.percent(25)),CSS.in(1).to("px").value,CSS.turn(.5).to("deg").value,
  CSS.kHz(1).to("Hz").value,CSS.px(96).equals(CSS.in(1)),CSS.number(2).equals(2,CSS.number(2)));
const box=CSS.number(2);
log.push(box.equals(3,{valueOf(){box.value=3;return 3}}));
for(const fn of [()=>CSSNumericValue.parse("1s 2ms"),()=>n.to("px"),()=>n.value=Infinity,
                 ()=>new CSSUnitValue(7,"bad"),()=>CSS.s(NaN),()=>CSSNumericValue.prototype.to.call({},"s")]){
  try{fn()}catch(e){log.push(e.name)}
}
log.push(n.value);document.title=log.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "true/true/true/1.23456789/1/1234.56789/0.125/25%/96/180/1000/false/true/true/",
                "SyntaxError/TypeError/TypeError/TypeError/TypeError/TypeError/1.23456789"
            )
        );
    }

    #[test]
    fn typed_style_maps_are_live_and_reject_partial_updates() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{height:10px;background:green}</style>
<div style="width:20px"></div><script>
const el=document.querySelector('div'),map=el.attributeStyleMap,computed=el.computedStyleMap(),log=[];
const value=map.get('width');
log.push(map===el.attributeStyleMap,computed===el.computedStyleMap(),map instanceof StylePropertyMap,
    map instanceof StylePropertyMapReadOnly,computed instanceof StylePropertyMapReadOnly,typeof computed.set);
value.value=45;
log.push(el.style.width,computed.get('width'));
map.set("width",value);
log.push(el.style.width,computed.get('width'));
el.style.width="60px";log.push(map.get('width'));
map.set("transition-duration","1s, 2s");
try{map.append("transition-duration","3s",CSS.px(1))}catch(e){log.push(e.name)}
log.push(map.getAll("transition-duration").join(','));map.delete("transition-duration");
let calls=0;
map.forEach((items,key,self)=>{if(key==="width"&&self===map&&items[0].value===60)calls++});
log.push(map.size,calls);
map.set('width',CSSStyleValue.parse('width','calc(40px + 40px)'));
log.push(computed.get("width"));document.title=log.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            "true/true/true/true/true/undefined/20px/20px/45px/45px/60px/TypeError/1s,2s/1/1/80px"
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 80) * 4;
        assert_eq!(image[at - 4..at], [0, 128, 0, 255]);
        assert_eq!(image[at..at + 4], [255; 4]);
    }

    #[test]
    fn typed_style_variables_roundtrip_and_bound_fallback_cycles() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const el=document.querySelector("div"),map=el.attributeStyleMap,out=[];
const pieces=new CSSUnparsedValue(["1px"]),v=new CSSVariableReferenceValue("--space",pieces);
const a=new CSSUnparsedValue([v]);
out.push(String(a));pieces[0]='7px';out.push(String(a));
pieces[0]=v;out.push(String(a)==='');
map.set('--X',new CSSUnparsedValue(['20px']));
map.set('width','var(--X, 5px)');
const ref=map.get('width')[0];
out.push(ref.variable,String(ref.fallback).trim(),map.has('--x'),map.has('--X'),el.computedStyleMap().get("width"));
const kw=new CSSKeywordValue('auto');
try{kw.value=''}catch(e){out.push(e.name)}
out.push(kw.value);document.title=out.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            "var(--space,1px)/var(--space,7px)/true/--X/5px/false/true/20px/TypeError/auto"
        );
    }

    #[test]
    fn css_math_shared_operands_drive_animation_and_keep_position_on_error() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;background:green}</style>
<div></div><script>
const x=document.querySelector('div'),a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
const t=CSS.ms(50),sum=new CSSMathSum(CSS.s(.25),t),out=[];
const product=new CSSMathProduct(sum,2);
a.pause();a.currentTime=product;
out.push(a.currentTime,getComputedStyle(x).marginLeft,sum.values instanceof CSSNumericArray,
    product instanceof CSSMathValue,product instanceof CSSNumericValue,
    sum.values[1]===t,[...sum.values].length);
t.value=125;
Object.defineProperty(sum,'values',{get(){throw Error('unexpected getter')}});
a.currentTime=product;
out.push(String(product),a.currentTime,getComputedStyle(x).marginLeft);
try{a.currentTime=new CSSMathSum(CSS.ms(1),CSS.percent(5))}catch(e){out.push(e.name)}
out.push(a.currentTime);
document.title=out.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 100).unwrap();
        assert_eq!(
            page.title,
            "600/120px/true/true/true/true/2/calc((0.25s + 125ms) * 2)/750/150px/TypeError/750"
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 150) * 4;
        assert_eq!(image[at - 4..at], [255; 4]);
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
    }

    #[test]
    fn css_math_parses_precedence_and_bounds_recursive_expressions() {
        let mut page = shadow_page(
            r#"<!doctype html><body><script>
const parse=CSSNumericValue.parse,out=[];
const v=parse('calc(9em - 8px + 1vh + (2 * min(10px, 20%)))');
out.push(String(v),v.equals(parse(String(v))),v.type().percentHint);
out.push(parse('calc(1s - 2 * (50ms + 75ms))').to('ms').value,
    parse('clamp(500ms, 2s, 1s)').to('s').value,
    parse('calc(2in / 96px)').to('number').value);
for(const value of ['calc(1px+ 2px)','calc(1px +2px)','calc(1 + 2px)','calc(1ms) 3px',
    'max(1px, 1s)','clamp(1,2)','calc(1 + )','calc('.repeat(80)+'1'+')'.repeat(80)]){
  try{parse(value);out.push(value)}catch(e){out.push(e.name)}
}
let x=CSS.number(1);
try{for(let i=0;i<30;i++)x=new CSSMathSum(x,x)}catch(e){out.push(e.name)}
document.title=out.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 100).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "calc(9em - 8px + 1vh + (2 * min(10px, 20%)))/true/length/750/1/2/",
                "SyntaxError/SyntaxError/SyntaxError/SyntaxError/SyntaxError/SyntaxError/SyntaxError/SyntaxError/RangeError"
            )
        );
    }

    #[test]
    fn animation_typed_seek_and_pause_preserve_start_until_ready() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;background:green}</style>
<div></div><script>
const x=document.querySelector('div'),a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
const t=CSS.s(.5),log=[];
Object.defineProperty(t,'value',{get(){throw Error("getter must not run")}});
a.pause();a.currentTime=t;
function read(){log.push([a.currentTime,a.startTime,a.pending,a.playState,getComputedStyle(x).marginLeft].join('/'))}
read();a.startTime=CSS.ms(-250);read();a.pause();read();
a.play();read();a.startTime=null;read();
for(const unit of [CSS.px(2),CSS.deg(30),CSS.percent(50)]) {
  try{a.currentTime=unit}catch(e){log.push(e.name)}
}
a.currentTime=CSSNumericValue.parse('7.5e-1s');
setTimeout(()=>{read();document.title=log.join(' ')},100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "500//false/paused/100px 250/-250/false/running/50px ",
                "250/-250/true/paused/50px 250/-250/true/running/50px ",
                "250//false/paused/50px TypeError TypeError TypeError 750//false/paused/150px"
            )
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 150) * 4;
        assert_eq!(image[at - 4..at], [255; 4]);
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
    }

    #[test]
    fn animation_finish_listener_added_by_promise_observes_queued_event() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const a=document.querySelector('div').animate({},80),log=[];
function onFinish(e){
  log.push(e.type,e.currentTime,e.timelineTime>=66.5&&e.timelineTime<=66.8,e.target===a);
  document.title=log.join('/');
}
a.finished.then(()=>{log.push('resolved',a.playState);a.addEventListener('finish',onFinish)});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(page.title, "resolved/finished/finish/80/true/true");
    }

    #[test]
    fn animation_rate_changes_preserve_position_and_reverse_finish_once() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;margin-left:10px;background:green}</style>
<div></div><script>
const x=document.querySelector('div'),log=[];
for(const type of ['animationstart','animationcancel','animationend'])
  document.addEventListener(type,()=>log.push(type));
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
function read(){
  log.push([a.currentTime,a.playState,a.pending,a.playbackRate,
            getComputedStyle(x).marginLeft,x.getAnimations()[0]===a].join('/'));
  document.title=log.join(' ');
}
a.onfinish=e=>{log.push(e.currentTime);read()};
a.finished.then(()=>log.push('done'));
setTimeout(()=>{
  read();a.updatePlaybackRate(2);read();a.ready.then(read);
},250);
setTimeout(()=>{read();a.reverse();read();a.ready.then(read)},500);
setTimeout(()=>{read();a.playbackRate=0},625);
setTimeout(()=>{read();a.playbackRate=-1},750);
setTimeout(read,1000);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 1400).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "250/running/false/1/50px/true ",
                "250/running/true/1/50px/true ",
                "250/running/false/2/50px/true ",
                "750/running/false/2/150px/true ",
                "750/running/true/2/150px/true ",
                "750/running/false/-2/150px/true ",
                "500/running/false/-2/100px/true ",
                "500/running/false/0/100px/true ",
                "250/running/false/-1/50px/true ",
                "done ",
                "0 ",
                "0/finished/false/-1/0px/true"
            )
        );
    }

    #[test]
    fn animation_transfer_to_double_rate_preserves_hold_time() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),log=[];
const a=x.animate({opacity:[0,1]},1000),b=x.animate({},1000);
b.pause();b.currentTime=500;b.playbackRate=2;
b.effect=a.effect;b.play();
function read(){log.push([a.effect===null,b.currentTime,b.playbackRate,getComputedStyle(x).opacity,x.getAnimations().length].join('/'));document.title=log.join(' ')}
read();setTimeout(read,125);setTimeout(read,260);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 350).unwrap();
        assert_eq!(
            page.title,
            concat!("true/500/2/0.5/1 ", "true/750/2/0.75/1 ", "true/1000/2/1/0")
        );
    }

    #[test]
    fn animation_timeline_reconnection_tracks_running_and_paused_effects() {
        let mut page = shadow_page(
            r#"<!doctype html><style>div{margin-left:10px}</style><div></div><script>
const x=document.querySelector('div'),log=[];
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
function read(){
  log.push([a.currentTime,a.startTime,a.playState,a.timeline===document.timeline,
            getComputedStyle(x).marginLeft].join('/'));
  document.title=log.join(' ');
}
setTimeout(()=>{read();a.timeline=null;read()},250);
setTimeout(()=>{a.timeline=document.timeline;read();a.pause();a.ready.then(()=>{a.timeline=null;read()})},500);
setTimeout(()=>{a.timeline=document.timeline;read()},750);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 800).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "250/0/running/true/50px ",
                "/0/running/false/10px ",
                "500/0/running/true/100px ",
                "500//paused/false/100px ",
                "500//paused/true/100px"
            )
        );
    }

    #[test]
    fn animation_failed_reverse_keeps_pending_rate_and_ready_promise() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),log=[];
const a=x.animate({opacity:[0,1]},{duration:1000,iterations:Infinity});
a.currentTime=-250;
a.updatePlaybackRate(2);
const ready=a.ready;
for(const change of [()=>a.reverse(),()=>a.updatePlaybackRate(NaN),
    ()=>a.playbackRate=Infinity,()=>a.timeline=x]) {
  try{change()}catch(e){log.push(e.name)}
}
log.push(a.pending,a.ready===ready,a.playbackRate,a.currentTime);
ready.then(()=>{
  log.push(a.pending,a.playbackRate,a.timeline===document.timeline);
  document.title=log.join('/');
});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 50).unwrap();
        assert_eq!(
            page.title,
            "InvalidStateError/TypeError/TypeError/TypeError/true/true/1/-250/false/2/true"
        );
    }

    #[test]
    fn animation_rate_reversal_paints_at_requested_time_without_timers() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;margin-left:10px;background:green}</style>
<div></div><script>
const x=document.querySelector('div');
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
a.currentTime=800;a.updatePlaybackRate(2);a.reverse();
a.ready.then(()=>document.title=[a.playbackRate,a.currentTime,a.playState].join('/'));
</script>"#,
            crate::script::Mode::Virtual,
        );
        for (ms, x) in [(0, 160), (100, 120), (200, 80), (300, 40), (400, 0)] {
            crate::script::pump(&mut page, ms).unwrap();
            assert_eq!(page.title, "-2/800/running");
            let image = page.render(360, 300, 1.);
            let at = (5 * 360 + x) * 4;
            assert_eq!(image[at..at + 4], [0, 128, 0, 255], "at {ms} ms");
            assert_eq!(image[at + 40..at + 44], [255; 4], "at {ms} ms");
        }
    }

    #[test]
    fn animation_effect_switches_target_and_restores_paused_pixels() {
        let mut page = shadow_page(
            r#"<!doctype html><style>div{margin-left:10px;width:10px;height:10px;background:green}body{margin:0}</style>
<div></div><div></div><script>
const [x,y]=document.querySelectorAll("div");
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'}),original=a.effect;
const replacement=new KeyframeEffect(y,{marginLeft:['100px','300px']},{duration:2000,fill:'both'}),log=[];
function read(){
 log.push([a.playState,a.currentTime,a.effect===original,a.effect===replacement,
  getComputedStyle(x).marginLeft,getComputedStyle(y).marginLeft,x.getAnimations().includes(a),y.getAnimations().includes(a)].join('/'));document.title=log.join(' ')
}
a.pause();a.currentTime=500;read();
a.effect=replacement;read();
a.effect=null;read();
a.effect=original;read();
setTimeout(read,100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "paused/500/true/false/100px/10px/true/false ",
                "paused/500/false/true/10px/150px/false/true ",
                "paused/500/false/false/10px/10px/false/false ",
                "paused/500/true/false/100px/10px/true/false ",
                "paused/500/true/false/100px/10px/true/false"
            )
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 100) * 4;
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(image[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_constructor_takes_effect_without_cancelling_previous_animation() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div');
const a=x.animate({opacity:[0,1]},1000),e=a.effect,log=[];
a.finished.then(()=>log.push('done'));
const b=new Animation(e);b.play();
log.push(a.effect===null,b.effect===e,a.playState,b.playState,x.getAnimations().length,x.getAnimations()[0]===b);
setTimeout(()=>{log.push(b.currentTime,getComputedStyle(x).opacity);document.title=log.join('/')},500);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 650).unwrap();
        assert_eq!(page.title, "true/true/finished/running/1/true/done/500/0.5");
    }

    #[test]
    fn animation_effect_transfer_preserves_both_positions_and_detaches_old_effect() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;margin-left:10px;background:green}</style>
<div></div><div></div><script>
const [x,y]=document.querySelectorAll('div');
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
const b=y.animate({marginLeft:['400px','600px']},{duration:2000,fill:'both'});
a.pause();a.currentTime=300;
b.pause();b.currentTime=750;
const e=a.effect,f=b.effect,log=[];
b.effect=e;b.effect=e;
function read(){
 log.push([a.effect===null,b.effect===e,a.playState,a.currentTime,b.playState,b.currentTime,
    x.getAnimations().length,x.getAnimations()[0]===b,y.getAnimations().length,
    getComputedStyle(x).marginLeft,getComputedStyle(y).marginLeft].join('/'));
 document.title=log.join(' ');
}
read();
f.setKeyframes({marginLeft:['40px','80px']});f.target=x;read();
setTimeout(read,100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "true/true/paused/300/paused/750/1/true/0/150px/10px ",
                "true/true/paused/300/paused/750/1/true/0/150px/10px ",
                "true/true/paused/300/paused/750/1/true/0/150px/10px"
            )
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 150) * 4;
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(image[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_effect_failure_preserves_both_associations() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),log=[];
const a=x.animate({opacity:[0,1]},1000),e=a.effect;
a.pause();a.currentTime=500;
const b=x.animate({},1000),f=b.effect;b.pause();b.playbackRate=2;
const invalid=new KeyframeEffect(x,{opacity:[1,0]},{duration:1000,endDelay:1});
for(const v of [invalid,{},new Animation(),x,7]){try{b.effect=v}catch(err){log.push(err.name)}}
log.push(a.effect===e,b.effect===f,getComputedStyle(x).opacity,a.currentTime,a.playState,x.getAnimations().length);
document.title=log.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 100).unwrap();
        assert_eq!(
            page.title,
            "TypeError/TypeError/TypeError/TypeError/TypeError/true/true/0.5/500/paused/2"
        );
    }

    #[test]
    fn animation_running_replacement_keeps_time_and_moves_finish_deadline() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),a=x.animate({marginLeft:['0px','200px']},1000),out=[];
const k=new KeyframeEffect(x,{marginLeft:['100px','500px']},{duration:2000,fill:'both'});
const p=a.finished;p.then(()=>out.push('done'));
function read(){out.push([a.currentTime,a.playState,getComputedStyle(x).marginLeft,p===a.finished].join('/'));document.title=out.join(' ')}
setTimeout(()=>{read();a.effect=k;read()},250);
setTimeout(read,500);setTimeout(read,1200);setTimeout(read,2050);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 2100).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "250/running/50px/true ",
                "250/running/150px/true ",
                "500/running/200px/true ",
                "1200/running/340px/true ",
                "done ",
                "2000/finished/500px/true"
            )
        );
    }

    #[test]
    fn animation_zero_duration_fill_follows_script_clock_and_direction() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}div{width:10px;height:10px;margin-left:10px;background:green}</style>
<div></div><script>
const x=document.querySelector('div'),log=[];
for(const type of ['animationstart','animationcancel','animationend'])
  document.addEventListener(type,()=>log.push(type));
const a=x.animate({marginLeft:['50px','150px']},{delay:100,fill:'both'}),e=a.effect;
function read(){
  const list=x.getAnimations();
  log.push([a.playState,a.currentTime,e.getComputedTiming().progress,
            getComputedStyle(x).marginLeft,list.length,list[0]===a].join('/'));
  document.title=log.join(' ');
}
read();
setTimeout(read,50);
setTimeout(()=>{
  read();a.effect=null;read();a.effect=e;read();
  e.updateTiming({direction:'reverse'});read();
  e.updateTiming({direction:'normal',iterations:1.5});read();
},125);
setTimeout(read,200);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 250).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "running/0/0/50px/1/true ",
                "running/50/0/50px/1/true ",
                "finished/100/1/150px/1/true ",
                "finished/100//10px/0/false ",
                "finished/100/1/150px/1/true ",
                "finished/100/0/50px/1/true ",
                "finished/100/0.5/100px/1/true ",
                "finished/100/0.5/100px/1/true"
            )
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 100) * 4;
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(image[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_promise_checkpoints_and_explicit_finish() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),a=x.animate({},1000),log=[];
function print(){document.title=log.join('/')}
const p=a.finished;
a.onfinish=e=>{log.push(e.type,e.currentTime,e.target===a,e instanceof AnimationPlaybackEvent);print()};
p.then(()=>{log.push('resolved');print()});
a.currentTime=1000;a.currentTime=375;log.push(a.finished===p);
queueMicrotask(()=>{log.push(a.playState);print()});
setTimeout(()=>{log.push('before');a.finish();a.currentTime=500;log.push(a.finished===p);print()},40);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 400).unwrap();
        assert_eq!(
            page.title,
            "true/running/before/false/resolved/finish/1000/true/true"
        );
    }

    #[test]
    fn animation_cancel_rejects_ready_before_finished() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),a=x.animate({},100),log=[];
a.ready.catch(e=>log.push('ready-'+e.name));a.finished.catch(e=>log.push('finished-'+e.name));
a.oncancel=()=>{log.push('cancel');document.title=log.join('/')};
a.cancel();a.cancel();log.push(a.pending,a.playState);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 400).unwrap();
        assert_eq!(
            page.title,
            "false/idle/ready-AbortError/finished-AbortError/cancel"
        );
    }

    #[test]
    fn animation_listener_survives_removing_the_painted_rule() {
        for change in ["a.effect.target=null", "a.effect.setKeyframes([])"] {
            let html = format!(
                r#"<!doctype html><title>pending</title><div></div><script>
const a=document.querySelector('div').animate({{opacity:[1,0]}},100);
a.onfinish=e=>document.title=[e.type,e.currentTime,Math.round(e.timelineTime),a.playState].join('/');
{change};
</script>"#
            );
            let mut page = shadow_page(&html, crate::script::Mode::Virtual);
            crate::script::pump(&mut page, 99).unwrap();
            assert_eq!(page.title, "pending", "{change}");
            crate::script::pump(&mut page, 100).unwrap();
            assert_eq!(page.title, "finish/100/100/finished", "{change}");
        }
    }

    #[test]
    fn animation_listener_only_replay_gets_one_finish_per_run() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),a=x.animate({},100),seen=[];
a.addEventListener('finish',ev=>{
  seen.push(ev.currentTime,Math.round(ev.timelineTime),ev.target===a,ev.isTrusted);
  if(seen.length===4)a.play();
  document.title=seen.join('/');
});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 400).unwrap();
        assert_eq!(page.title, "100/100/true/true/100/200/true/true");
    }

    #[test]
    fn animation_finish_listener_restarts_removed_effect_and_paints_again() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}div{width:10px;height:10px;background:green;margin-left:10px}</style>
<div></div><script>
const x=document.querySelector("div"),a=x.animate({marginLeft:['0px','200px']},1000);
const log=[],first=a.ready;
a.onfinish=event=>{
 log.push(event.currentTime,getComputedStyle(x).marginLeft,x.getAnimations().length);
 a.play();
 log.push(a.pending,a.ready!==first,x.getAnimations()[0]===a);
 a.ready.then(()=>log.push(a.pending));
};
a.ready.then(()=>a.finish());
setTimeout(()=>{
 log.push(a.currentTime,getComputedStyle(x).marginLeft);
 document.title=log.join('/');
},250);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(page.title, "1000/10px/0/true/true/true/false/250/50px");
        let pixels = page.render(360, 300, 1.);
        let at = (5 * 360 + 60) * 4;
        assert_eq!(pixels[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(pixels[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_cancel_samples_timeline_without_frame_callbacks() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
body{margin:0}div{margin-left:10px;width:10px;height:10px;background:green}
</style><div></div><div></div><script>
const [x,y]=document.querySelectorAll('div');
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'});
const log=[];
function read(){
  log.push([a.playState,a.currentTime,getComputedStyle(x).marginLeft,
      getComputedStyle(y).marginLeft].join('/'));
}
a.oncancel=event=>log.push('cancel-'+Math.round(event.timelineTime));
a.finished.catch(err=>log.push(err.name));
setTimeout(()=>{
  log.push(Math.round(document.timeline.currentTime));
  read();a.cancel();read();a.effect.target=y;a.play();read();
  a.finished.then(()=>log.push('done'));
},250);
setTimeout(()=>{a.pause();read()},500);
setTimeout(()=>{read();a.play()},625);
setTimeout(()=>{read();document.title=log.join(' ')},1400);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 1600).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "250 running/250/50px/10px idle//10px/10px running/0/10px/0px ",
                "AbortError cancel-250 paused/250/10px/50px paused/250/10px/50px done finished/1000/10px/200px"
            )
        );
        let pixels = page.render(360, 300, 1.);
        let at = (15 * 360 + 200) * 4;
        assert_eq!(pixels[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(pixels[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_cancel_clears_style_and_seeks_same_effect() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
body{margin:0}div{width:10px;height:10px;margin-left:10px;background:green}
</style><div></div><script>
const x=document.querySelector('div'),a=x.animate({marginLeft:['0px','200px']},
    {duration:1000,fill:'both'}),e=a.effect,values=[];
function read(){
 values.push([a.playState,a.currentTime,a.startTime,getComputedStyle(x).marginLeft,
    x.getAnimations().length].join('/'));
}
a.pause();a.currentTime=500;read();
const old=a.finished;old.catch(err=>values.push(err.name));
a.oncancel=event=>values.push([event.type,event.target===a,event.currentTime===null,
    event.timelineTime,event instanceof AnimationPlaybackEvent].join('/'));
a.cancel();read();
const promise=a.finished;
a.cancel();values.push(old!==promise && promise===a.finished && e===a.effect);
a.currentTime=250;read();
setTimeout(()=>{read();document.title=values.join(' ')},100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "paused/500//100px/1 idle///10px/0 true paused/250//50px/1 ",
                "AbortError cancel/true/true/0/true paused/250//50px/1"
            )
        );
        let pixels = page.render(360, 300, 1.);
        let at = (5 * 360 + 50) * 4;
        assert_eq!(pixels[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(pixels[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_cancel_rejects_only_once_and_can_restart() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector("div"),a=x.animate({},1000),log=[];
a.addEventListener('cancel',ev=>log.push(ev.type));
a.finished.catch(err=>log.push(err.name));
a.cancel();a.cancel();log.push(a.playState);
a.finished.then(anim=>log.push(anim===a));
a.play();
setTimeout(()=>{log.push(a.overallProgress);a.finish();log.push(a.overallProgress)},500);
setTimeout(()=>document.title=log.join('/'),600);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 700).unwrap();
        assert_eq!(page.title, "idle/AbortError/cancel/0.5/1/true");
    }

    #[test]
    fn animation_cancelled_finished_promise_is_handled_by_default() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
let errors=0;
window.addEventListener('unhandledrejection',()=>errors++);
const a=document.querySelector('div').animate({},1000);
const pending=a.finished;
a.cancel();
const event=new AnimationPlaybackEvent('cancel',{timelineTime:45.5});
setTimeout(()=>document.title=[errors,event.currentTime===null,event.timelineTime,
    event.bubbles,event.cancelable].join('/'),100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(page.title, "0/true/45.5/false/false");
    }

    #[test]
    fn animation_retarget_preserves_paused_position_and_suppresses_private_events() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
body{margin:0}div{width:10px;height:10px;background:green;margin-left:10px}
</style><div></div><div></div><script>
const [x,y]=document.querySelectorAll('div'),values=[];
let leaked=0;
for(const type of ['animationstart','animationcancel','animationend'])
  document.addEventListener(type,()=>leaked++);
const a=x.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both'}),e=a.effect;
function read(){
  values.push([getComputedStyle(x).marginLeft,getComputedStyle(y).marginLeft,
    x.getAnimations().includes(a),y.getAnimations().includes(a)].join('/'));
}
a.pause();a.currentTime=500;read();
e.setKeyframes({marginLeft:['200px','300px']});read();
e.target=y;read();e.setKeyframes([]);read();
e.setKeyframes([{marginLeft:'0px'},{marginLeft:'100px'}]);read();
e.target=null;read();e.target=x;
setTimeout(()=>{
 read();document.title=[...values,a.playState,a.currentTime,leaked].join(' ');
},100);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(
            page.title,
            concat!(
                "100px/10px/true/false 250px/10px/true/false 10px/250px/false/true ",
                "10px/10px/false/true 10px/50px/false/true 10px/10px/false/false ",
                "50px/10px/true/false paused 500 0"
            )
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 50) * 4;
        assert_eq!(image[at..at + 4], [0, 128, 0, 255]);
        assert_eq!(image[at - 4..at], [255; 4]);
    }

    #[test]
    fn animation_keyframe_snapshots_follow_stylesheet_changes() {
        let page = shadow_page(
            r#"<!doctype html><style>
@keyframes slide{from{margin-left:0;opacity:0}50%{opacity:0.4}to{margin-left:200px;opacity:1}}
div{animation:slide 1s linear both}</style><div></div><script>
const a=document.querySelector('div').getAnimations()[0];a.pause();a.currentTime=500;
const e=a.effect, f=e.getKeyframes();
document.styleSheets[0].cssRules[0].cssRules[1].style.opacity='0.8';
const current=e.getKeyframes();
document.title=[f.length,f[0].marginLeft,f[1].computedOffset,f[1].opacity,
    current[1].opacity,current[2].marginLeft,current[2].offset].join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        assert_eq!(page.title, "3/0px/0.5/0.4/0.8/200px/1");
    }

    #[test]
    fn animation_invalid_keyframes_preserve_current_effect() {
        let page = shadow_page(
            r#"<!doctype html><div></div><script>
const x=document.querySelector('div'),a=x.animate({marginLeft:['0px','200px']},1000);
a.pause();a.currentTime=500;
const e=a.effect,f=e.getKeyframes();f[0].marginLeft='60px';
let error;
try { e.setKeyframes([{offset:0.8,marginLeft:'80px'},{offset:0.2,marginLeft:'20px'}]); }
catch(err){ error=err.name; }
document.title=[error,e.getKeyframes()[0].marginLeft,a.playState,a.currentTime,
    getComputedStyle(x).marginLeft].join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        assert_eq!(page.title, "TypeError/0px/paused/500/100px");
    }

    #[test]
    fn animation_control_tracks_pixels_across_pause_seek_and_resume() {
        for transition in [false, true] {
            let effect = if transition {
                "transition:margin-left 1s linear"
            } else {
                "animation:slide 1s linear both"
            };
            let change = if transition {
                "style.marginLeft;el.style.marginLeft='200px'"
            } else {
                ""
            };
            let html = format!(
                r#"<!doctype html><style>
@keyframes slide{{from{{margin-left:0}}to{{margin-left:200px}}}}
body{{margin:0}}div{{margin-left:0;width:20px;height:20px;background:green;{effect}}}
</style><div></div><script>
const el=document.querySelector('div'),style=getComputedStyle(el);
{change};
const a=el.getAnimations()[0];
function read(){{document.title=[a.playState,a.currentTime,style.marginLeft].join('/')}}
setTimeout(()=>{{a.pause();read()}},250);
setTimeout(read,400);
setTimeout(()=>{{a.currentTime=625;read()}},500);
setTimeout(()=>{{a.play();read()}},600);
setTimeout(read,850);
setTimeout(()=>{{a.finish();read()}},900);
</script>"#
            );
            let mut page = shadow_page(&html, crate::script::Mode::Virtual);
            for (ms, state, time, x) in [
                (250, "paused", 250, 50),
                (400, "paused", 250, 50),
                (500, "paused", 625, 125),
                (600, "running", 625, 125),
                (850, "running", 875, 175),
                (900, "finished", 1000, 200),
            ] {
                crate::script::pump(&mut page, ms).unwrap();
                let image = page.render(360, 300, 1.);
                assert_eq!(
                    page.title,
                    format!("{state}/{time}/{x}px"),
                    "{ms}ms {effect}"
                );
                let at = (3600 + x) * 4;
                assert_eq!(image[at..at + 4], [0, 128, 0, 255], "{ms}ms {effect}");
                assert_eq!(image[at - 4..at], [255; 4]);
            }
        }
    }

    #[test]
    fn animation_transition_replay_renews_finished_and_keeps_handle() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
div{margin-left:0;transition:margin-left 1s linear}
</style><div></div><script>
const el=document.querySelector('div'),s=getComputedStyle(el),log=[];
s.marginLeft;el.style.marginLeft='200px';
const a=el.getAnimations()[0],done=a.finished;
done.then(v=>{
  log.push(v===a,done===a.finished,a.currentTime);
  a.play();
  log.push(done!==a.finished,s.marginLeft);
});
a.finish();
setTimeout(()=>{log.push(el.getAnimations()[0]===a,a.playState,a.currentTime,s.marginLeft);document.title=log.join('/')},250);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(page.title, "true/true/1000/true/0px/true/running/250/50px");
    }

    #[test]
    fn animation_natural_end_resolves_and_infinite_finish_throws() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
@keyframes shift{from{margin-left:0}to{margin-left:200px}}
div{animation:shift 0.2s linear both}span{animation:shift 1s infinite}
</style><div></div><span></span><script>
const a=document.querySelector('div').getAnimations()[0],log=[];
try{document.querySelector('span').getAnimations()[0].finish()}catch(err){log.push(err.name)}
a.finished.then(v=>{log.push(v===a,a.playState,a.currentTime);document.title=log.join('/')});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 350).unwrap();
        assert_eq!(page.title, "InvalidStateError/true/finished/200");
    }

    #[test]
    fn animation_invalid_offsets_leave_no_effect_and_missing_offsets_interpolate() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><script>
const el=document.querySelector('div'),r=[];
for(const offsets of [[1,0],[-0.01,1],[0,1.1],[0,NaN]]){try{el.animate(offsets.map(offset=>({offset,opacity:0})),1000)}catch(e){r.push(e.name)}}
r.push(el.getAnimations().length);
const a=el.animate([{marginLeft:'0px'},{marginLeft:'120px'},{marginLeft:'200px'}], {duration:1000,fill:'both'});
a.pause();a.currentTime=250;
r.push(getComputedStyle(el).marginLeft);
document.title=r.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(page.title, "TypeError/TypeError/TypeError/TypeError/0/60px");
    }

    #[test]
    fn animation_stale_transition_cannot_displace_replacement() {
        let mut page = shadow_page(
            r#"<!doctype html><style>div{margin-left:0;transition:margin-left 1s linear}</style><div></div>
<script>
const el=document.querySelector('div'),s=getComputedStyle(el),results=[];
s.marginLeft;el.style.marginLeft='200px';
const a=el.getAnimations()[0];
a.finish();
el.style.marginLeft='400px';
const b=el.getAnimations()[0];
results.push(a!==b);
try{a.play();results.push('played')}catch(err){results.push(err.name)}
setTimeout(()=>{results.push(b===el.getAnimations()[0],s.marginLeft);document.title=results.join('/')},250);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(page.title, "true/InvalidStateError/true/250px");
    }

    #[test]
    fn animation_removing_last_scripted_target_clears_private_sheet() {
        let mut page = shadow_page(
            r#"<!doctype html><div></div><span></span>
<script>
const el=document.querySelector('div');
const a=el.animate([{opacity:0},{opacity:1}],1000);
el.remove();
const other=document.querySelector('span');
document.title=[getComputedStyle(other).opacity,document.adoptedStyleSheets.length].join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 200).unwrap();
        assert_eq!(page.title, "1/0");
    }

    #[test]
    fn animation_rewind_and_alternate_seek_preserve_effect_identity() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>@keyframes shift{from{margin-left:0}to{margin-left:200px}}
div{animation:shift 1s linear 3 alternate both}</style><div></div>
<script>
const el=document.querySelector('div'),s=getComputedStyle(el),a=el.getAnimations()[0],log=[];
a.pause();
for(let time of [1250,2250,250]){a.currentTime=time;log.push(s.marginLeft)}
a.finish();log.push(s.marginLeft);a.play();
setTimeout(()=>{log.push(a.playState,a.currentTime,s.marginLeft,a===el.getAnimations()[0]);document.title=log.join('/')},500);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 550).unwrap();
        assert_eq!(page.title, "150px/50px/50px/200px/running/500/100px/true");
    }

    #[test]
    fn animation_scripted_property_frames_do_not_mutate_the_author_dom() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}div{width:20px;height:20px;background:green}</style>
<div id="box"></div><script>
const el=document.getElementById('box'),s=getComputedStyle(el);
let events=0;
document.addEventListener('animationstart',()=>events++);
const a=el.animate({marginLeft:['0px','200px']},{duration:1000,fill:'both',id:'move'});
a.pause();a.currentTime=625;
setTimeout(()=>document.title=[a.id,a.playState,el.getAnimations()[0]===a,a instanceof CSSAnimation,s.marginLeft,el.hasAttribute('style'),document.styleSheets.length,document.adoptedStyleSheets.length,events].join('/'),250);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 500).unwrap();
        assert_eq!(page.title, "move/paused/true/false/125px/false/1/0/0");
        let frame = page.render(360, 300, 1.);
        let offset = (10 * 360 + 130) * 4;
        assert_eq!(frame[offset..offset + 4], [0, 128, 0, 255]);
    }

    #[test]
    fn animation_virtual_time_matches_script_and_paint() {
        let html = r#"<!doctype html><style>
body {margin:0} div {width:40px;height:60px;animation:slide 1s linear both}
@keyframes slide {from{margin-left:0;background-color:rgb(0,40,200)} to{margin-left:200px;background-color:rgb(200,40,0)}}
</style><div id="box"></div>
<script>
const el=document.getElementById("box"),s=getComputedStyle(el);
function read(){document.title=[el.getBoundingClientRect().x,s.marginLeft,s.backgroundColor].join('/')}
read();for(const t of [250,500,750,1000])setTimeout(read,t);
</script>"#;
        use crate::script::Mode;
        for mode in [Mode::Virtual, Mode::Disabled] {
            let mut page = shadow_page(html, mode);
            page.resolve();
            for (ms, x) in [
                (0, 0u8),
                (250, 50),
                (500, 100),
                (750, 150),
                (1000, 200),
                (1250, 200),
                (500, 200),
            ] {
                if mode == Mode::Virtual {
                    crate::script::pump(&mut page, ms).unwrap();
                }
                page.advance_frame(Duration::from_millis(ms.into()));
                let pixels = page.render(360, 300, 1.);
                if mode == Mode::Virtual {
                    assert_eq!(page.title, format!("{x}/{x}px/rgb({x}, 40, {})", 200 - x));
                }
                let at = (10 + usize::from(x) + 360 * 30) * 4;
                assert_eq!(pixels[at..at + 3], [x, 40, 200 - x]);
                assert_eq!(pixels[at + 40 * 4..at + 40 * 4 + 3], [255; 3]);
                assert_eq!(page.animation_delay().is_some(), x < 200);
            }
        }
    }

    #[test]
    fn animation_paused_keyframes_refresh_without_changing_the_name() {
        let mut page = shadow_page(
            r#"<!doctype html><style>
div{animation:shift 1s paused linear -0.5s both,grow 1s paused linear -0.5s both;width:40px;height:40px}
@keyframes shift{from{margin-left:0}to{margin-left:100px}}
@keyframes grow{from{width:40px}to{width:80px}}
</style><div id="box"></div>
<script>
const elem=document.getElementById("box"),s=getComputedStyle(elem),rules=document.styleSheets[0].cssRules,kf=rules[1],out=[];
function read(){out.push([s.marginLeft,s.width].join('/'));document.title=out.join(' ')}
read();kf.findRule("to").style.marginLeft="200px";read();
rules[2][1].style.width="160px";read();
kf.appendRule("50% {margin-left:170px}");read();
kf.deleteRule("50%");read();kf.name="aside";read();kf.name="shift";read();
</script>"#,
            crate::script::Mode::Virtual,
        );
        assert_eq!(
            page.title,
            "50px/60px 100px/60px 100px/100px 170px/100px 100px/100px 0px/100px 100px/100px"
        );
        page.resolve();
        assert!(page.animation_delay().is_none());
    }

    #[test]
    fn animation_running_and_filled_edits_preserve_progress() {
        let mut page = shadow_page(
            r#"<!doctype html><style>div{animation:slide 1s linear both;background:red;width:40px;height:20px}@keyframes slide{from{margin-left:0}to{margin-left:100px}}</style><div id="box"></div>
<script>
const s=getComputedStyle(document.getElementById("box")), k=document.styleSheets[0].cssRules[1];
function read(){document.title+=' '+s.marginLeft}
document.title='go'; read();
setTimeout(()=>{read();k[1].style.marginLeft='200px';read()},500);
setTimeout(()=>{read();k[0].keyText='25%';read()},750);
setTimeout(()=>{read();k[1].style.marginLeft='240px';read()},1000);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 1200).unwrap();
        assert_eq!(page.title, "go 0px 50px 100px 150px 133.333px 200px 240px");
    }

    #[test]
    fn animation_transition_uses_the_same_virtual_clock() {
        let mut page = shadow_page(
            r#"<!doctype html><style>div{transition:margin-left 1s linear; margin-left:0px}</style><div id="box"></div>
<script>
const el=document.getElementById('box'),s=getComputedStyle(el);
function read(){document.title+=' '+s.marginLeft}
document.title='go';read();el.style.marginLeft='200px';read();
for(const t of [250,500,750,1000,1200])setTimeout(read,t)
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 1200).unwrap();
        assert_eq!(page.title, "go 0px 0px 50px 100px 150px 200px 200px");
    }

    #[test]
    fn animation_rename_removes_last_effect_at_once() {
        let page = shadow_page(
            r#"<!doctype html><style>
@keyframes shift{from{margin-left:0}to{margin-left:100px}}
div{margin-left:5px;animation:shift 1s paused linear -0.5s both}
</style><div></div>
<script>
const css=getComputedStyle(document.querySelector("div")),kf=document.styleSheets[0].cssRules[0];
document.title=css.marginLeft;
kf.name="other";
document.title+="/"+css.marginLeft;
kf.name="shift";
document.title+="/"+css.marginLeft;
</script>"#,
            crate::script::Mode::Virtual,
        );
        assert_eq!(page.title, "50px/5px/50px");
    }

    #[test]
    fn animation_duplicate_selectors_keep_order_and_identity() {
        let page = shadow_page(
            r#"<!doctype html><style>
@keyframes move {from,50% {left:0} 0%,50% {left:20px} 50%,0% {left:30px}}
</style><script>
const sheet=document.styleSheets[0],k=sheet.cssRules[0],list=k.cssRules,last=k[1];
function check(ok,key){if(!ok)throw Error(key)}
check(k.findRule('from, 50%')===last && k.findRule('50%,from')===k[2],'order');
check(last.parentRule===k && last.style.parentRule===last && k[0]===list.item(0),'owner');
k.deleteRule('0%,50%');
check(last.parentRule===null && k.length===2 && k.findRule('from,50%')===k[0],'remove');
sheet.deleteRule(0);
check(k.parentStyleSheet===null && k[0].parentRule===k && k[0].parentStyleSheet===null,'detached');
k.appendRule('to {left:40px}');
check(list.length===3 && list[2].style.left==='40px','live');
document.title='ordered';
</script>"#,
            crate::script::Mode::Virtual,
        );
        assert_eq!(page.title, "ordered");
    }

    #[test]
    fn sheet_poster_ink_tracks_clicks_in_both_scopes() {
        for (w, h, x, y, points) in [
            (840, 620, [604., 670., 736.], 554., [(108, 182), (464, 182)]),
            (420, 665, [258., 314., 370.], 621., [(52, 134), (52, 384)]),
        ] {
            let mut page = Page::parse(
                include_str!("../examples/sheets.html"),
                "https://example.test/press",
                &fonts(),
                Some(crate::network::Client::new().resources()),
                crate::script::Mode::Live,
                Viewport::new(w, h, 1., Default::default()),
                Default::default(),
            );
            let first = page.render(w, h, 1.);
            for (i, ink, rgb) in [
                (1, "주홍", [196, 68, 38]),
                (2, "남색", [45, 66, 143]),
                (0, "청록", [0, 104, 94]),
            ] {
                page.click(x[i], y);
                let frame = page.render(w, h, 1.);
                assert_eq!(page.title, format!("{ink} 잉크 · 포스터 두 장"));
                for (left, top) in points {
                    let offset = (top * w + left) as usize * 4;
                    assert_eq!(frame[offset..offset + 3], rgb);
                }
                if i == 0 {
                    assert!(first == frame);
                }
            }
        }
    }

    #[test]
    fn sheet_shared_edit_repaints_document_and_shadow_root() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}.panel{height:40px;background:red}</style>
<div class="panel"></div><div id="host"></div>
<script>
const root=document.getElementById("host").attachShadow({mode:"open"});
root.innerHTML='<style>.panel{height:40px;background:lime}</style><div class="panel"></div>';
const panel=document.querySelector(".panel");
const sheet=new CSSStyleSheet();
sheet.replaceSync("@media all { .panel { background: blue } }");
const media=sheet.cssRules[0], rule=media.cssRules.item(0);
document.adoptedStyleSheets=[sheet];
root.adoptedStyleSheets.push(sheet);
const own=getComputedStyle(panel), shadow=getComputedStyle(root.querySelector(".panel"));
function report(){ document.title=own.backgroundColor+" / "+shadow.backgroundColor; }
let step=0;
panel.onclick=()=>{
  if (!step) rule.style.backgroundColor="yellow";
  else if(step===1) document.adoptedStyleSheets.pop();
  else if(step===2) media.media.mediaText="not all";
  else media.media.mediaText="screen";
  step++;
  report();
};
report();
</script>"#,
            crate::script::Mode::Live,
        );
        let blue = [0, 0, 255];
        let yellow = [255, 255, 0];
        let red = [255, 0, 0];
        let lime = [0, 255, 0];
        for (i, (a, b)) in [
            (blue, blue),
            (yellow, yellow),
            (red, yellow),
            (red, lime),
            (red, yellow),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 0 {
                page.click(10., 10.);
            }
            let css = |[r, g, b]: [u8; 3]| format!("rgb({r}, {g}, {b})");
            assert_eq!(page.title, format!("{} / {}", css(a), css(b)), "step {i}");
            shadow_colors(&mut page, 360, &[(10, a), (50, b)]);
        }
    }

    #[test]
    fn sheet_detached_rules_and_dom_source_are_independent() {
        let page = shadow_page(
            r#"<!doctype html>
<style id="src">p{color:red}</style><p>sample</p>
<script>
const source=document.getElementById('src'),sheet=source.sheet,list=sheet.cssRules;
const rule=list.item(0), live=getComputedStyle(document.querySelector("p"));
const watch=new MutationObserver(()=>{});
watch.observe(source,{childList:true,characterData:true,subtree:true});
function check(ok,key){if (!ok) throw Error(key)}
rule.style.color='green';
check(rule.style.parentRule===rule && live.color==='rgb(0, 128, 0)','style');
check(source.textContent==='p{color:red}' && watch.takeRecords().length===0,'source');
sheet.insertRule('div {}');
check(list[1]===rule && list.length===2 && sheet.rules===list,'insert');
sheet.deleteRule(1);
check(rule.parentStyleSheet===null && rule.parentRule===null,'detach');
rule.style.color='purple';
check(live.color==='rgb(0, 0, 0)','inert');
source.textContent='p { color: blue }';
check(sheet.ownerNode===null && source.sheet!==sheet && live.color==='rgb(0, 0, 255)','replace');
let threw=false;
try{document.adoptedStyleSheets=[source.sheet]}catch(e){threw=e.name==='NotAllowedError'}
check(threw && !document.adoptedStyleSheets.length,'reject');
document.title='independent';
</script>"#,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "independent");
    }

    #[test]
    fn cssom_cover_reads_the_painted_palette() {
        for (w, h, buttons, y) in [
            (840, 600, [605., 660., 720.], 507.),
            (420, 527, [256., 301., 355.], 468.),
        ] {
            let mut page = Page::parse(
                include_str!("../examples/cssom.html"),
                "https://example.test/cover",
                &fonts(),
                Some(crate::network::Client::new().resources()),
                crate::script::Mode::Live,
                Viewport::new(w, h, 1., Default::default()),
                Default::default(),
            );
            let first = page.render(w, h, 1.);
            for (i, title, rgb) in [
                (1, "봄 표지 · #D7EDD8", [215, 237, 216]),
                (2, "노을 표지 · #F5A08A", [245, 160, 138]),
                (0, "밤 표지 · #202655", [32, 38, 85]),
            ] {
                page.click(buttons[i], y);
                let frame = page.render(w, h, 1.);
                assert_eq!(page.title, title);
                let offset = (w as usize * 135 + w as usize / 2) * 4;
                assert_eq!(frame[offset..offset + 3], rgb);
                if i == 0 {
                    assert!(first == frame);
                }
            }
        }
    }

    #[test]
    fn cssom_computed_values_follow_inline_edits_and_clicks() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>
body { margin:0 }
#tile { width:25%;height:40px;background-color:var(--paint,red) }
#tile::before { content:""; color:lime }
</style>
<div id="tile"></div>
<script>
const el=document.getElementById('tile'), s=el.style, c=getComputedStyle(el);
function check(ok,why){ if(!ok) throw new Error(why) }
check(s===el.style && s instanceof CSSStyleDeclaration && c.width==='90px','initial');
check(getComputedStyle(el,'::before').color==='rgb(0, 255, 0)','pseudo');
const count=c.length;
s.setProperty('--paint','blue');
check(c.length===count+1 && c.item(count)==='--paint' && c[count]==='--paint','list');
s.setProperty('width','63px','IMPORTANT');
s.setProperty('width','-100px');
s.setProperty('width','','invalid');
check(c.width==='63px' && s.getPropertyPriority('width')==='important','priority');
s.width='75px';
check(c.width==='75px' && !s.getPropertyPriority('width'),'overwrite');
el.onclick=()=>{
    check(s.removeProperty('width')==='75px' && c.width==='90px','reset');
    check(s.removeProperty('--paint')==='blue' && c.length===count,'remove');
    check(c.backgroundColor==='rgb(255, 0, 0)','fallback');
    document.title='updated';
};
document.title='ready';
</script>"#,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "ready");
        shadow_colors(&mut page, 360, &[(10, [0, 0, 255])]);
        page.click(10., 10.);
        assert_eq!(page.title, "updated");
        shadow_colors(&mut page, 360, &[(10, [255, 0, 0])]);
    }

    #[test]
    fn cssom_selector_combinators_and_link_reflection() {
        let page = shadow_page(
            r##"<!doctype html>
<style>section > a[href="#new"] {color: blue}</style>
<section><em></em> <!-- gap --><i data-label="a + b,c"></i><a></a></section>
<script>
const a = document.querySelector('nav a, section>em + [data-label="a + b,c"]+a');
const live = getComputedStyle(a);
a.href = '#new';
if (a.matches('section > em~a') && !a.matches('em + a') &&
    a.href === 'https://example.test/component#new' &&
    live.color === 'rgb(0, 0, 255)') document.title='linked';
</script>"##,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "linked");
    }

    #[test]
    fn geometry_article_reflows_and_moves_highlights() {
        for (w, h, x, y) in [(840, 595, 680., 510.), (420, 470, 330., 410.)] {
            let mut page = Page::parse(
                include_str!("../examples/geometry.html"),
                "https://example.test/notes",
                &fonts(),
                Some(crate::network::Client::new().resources()),
                crate::script::Mode::Live,
                Viewport::new(w, h, 1., Default::default()),
                Default::default(),
            );
            let first = page.render(w, h, 1.);
            let lines = |frame: &[u8]| {
                let mut count = 0;
                let mut last = false;
                for row in frame
                    .chunks_exact(w as usize * 4)
                    .skip(if w > 500 { 330 } else { 220 })
                {
                    let mark = row
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|p| {
                            p[0] > 248 && (211..=236).contains(&p[1]) && (151..=190).contains(&p[2])
                        })
                        .count()
                        > 18;
                    count += usize::from(mark && !last);
                    last = mark;
                }
                count
            };
            let n = lines(&first);
            assert!(n >= 2, "{w} {}", page.title);
            assert!(page.title.ends_with(&format!("{n}줄")));
            page.click(x, y);
            let next = page.render(w, h, 1.);
            assert!(page.title.contains("1번째"), "{}", page.title);
            assert!(lines(&next) < n);
            page.click(x, y);
            page.click(x, y);
            assert!(first == page.render(w, h, 1.));
            page.click(x - 100., y);
            let enlarged = page.render(w, h + 450, 1.);
            assert!(lines(&enlarged) > n, "{w} {}", page.title);
            assert!(page.title.ends_with(&format!("{}줄", lines(&enlarged))));
        }
    }

    #[test]
    fn geometry_live_elements_and_transforms() {
        let page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}#outer{position:relative;margin:13px 17px;padding:11px;border:3px solid;width:200px}#target{width:45.5px;height:60px;margin:7px;padding:4px;border:1px solid}</style>
<div id=outer><div id=target></div></div>
<script>
const p=document.getElementById('outer'), c=p.firstElementChild;
const r=c.getBoundingClientRect(), list=c.getClientRects();
function check(x,s){if(!x)throw new Error(s)}
check(r instanceof DOMRect && r instanceof DOMRectReadOnly && r.x===38 && r.y===34 && r.width===55.5 && r.height===70,'initial');
check(list instanceof DOMRectList && list.length===1 && list.item(0)===list[0] && list.item(1)===null && [...list][0]===list[0],'list');
check(c.offsetParent===p && c.offsetLeft===18 && c.offsetTop===18 && c.offsetWidth===56 && c.clientWidth===54 && c.scrollWidth===54,'metrics');
c.style.width='72px';
check(c.getBoundingClientRect().width===82 && r.width===55.5 && list[0].width===55.5,'snapshot');
p.style.transform='translate(20px, 10px)';
c.style.transform='scale(2)';
const b=c.getBoundingClientRect();
check(b.left===17 && b.top===9 && b.width===164 && b.height===140 && c.offsetWidth===82,'transform');
p.style.display='none';
check(c.getClientRects().length===0 && c.getBoundingClientRect().left===0 && c.offsetParent===null,'hidden');
p.style.display='block';
check(c.getBoundingClientRect().width===164,'restored');
c.remove();
check(c.getClientRects().length===0 && c.getBoundingClientRect().width===0,'disconnected');
document.title='checked';
</script>"#,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "checked");
    }

    #[test]
    fn geometry_range_utf16_and_slot_position() {
        let page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}div{white-space:pre;font:20px/30px monospace;margin:10px;padding:10px}</style>
<div id=target>가a😀b
한글</div><script>
const host=document.querySelector('#target'),t=host.firstChild,r=new Range();
const root=host.attachShadow({mode:'closed'});
root.innerHTML='<section style="padding-top:12px"><slot></slot></section>';
function rect(a,b){r.setStart(t,a);r.setEnd(t,b);return r.getBoundingClientRect()}
const korean=rect(0,1), emoji=rect(2,4), partial=rect(2,3), next=rect(4,5), end=rect(5,5), start=rect(6,6);
const all=rect(0,8),rects=r.getClientRects();
const out=[korean.x===20,korean.y===32,korean.width>0,emoji.width>0,emoji.x===partial.x,emoji.width===partial.width,
 Math.abs(emoji.right-next.left)<.01,end.width===0,start.x===20,start.y-end.y===30,all.height===60,rects.length===2];
root.querySelector("slot").name="hidden";
out.push(r.getClientRects().length===0,rects.length===2);
document.title=out.every(Boolean)?"checked":JSON.stringify(out);
</script>"#,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "checked");
    }

    #[test]
    fn geometry_dom_rect_bindings() {
        let page = shadow_page(
            r#"<!doctype html><script>
const order=[],r=DOMRect.fromRect({get width(){order.push('w');return -4},get x(){order.push('x');return 12},
get height(){order.push('h');return -2},get y(){order.push('y');return 5}});
const frozen=DOMRectReadOnly.fromRect(r);
r.y=8;
let errors=0;
for(const f of [()=>DOMRect(),()=>DOMRect.fromRect(1),()=>new DOMRectList(),()=>DOMRect.prototype.toJSON.call({})]){
    try{f()}catch(e){if(e instanceof TypeError)errors++}
}
const ok=order.join('')==='hwxy' && errors===4 && r.top===6 && r.right===12 && r.bottom===8 && r.left===8 &&
 frozen instanceof DOMRectReadOnly && !(frozen instanceof DOMRect) && frozen.top===3 && !Reflect.set(frozen,'x',99) &&
 Number.isNaN(new DOMRect(Infinity,0,-Infinity).right) && Object.is(new DOMRect(-0).left,-0) &&
 Object.keys(frozen.toJSON()).join(',')==='x,y,width,height,top,right,bottom,left';
document.title=ok?'checked':'error '+errors;
</script>"#,
            crate::script::Mode::Live,
        );
        assert_eq!(page.title, "checked");
    }

    #[test]
    fn shadow_declarative_without_script_and_without_worker() {
        use crate::script::Mode;
        let html = r#"<!doctype html><style>body{margin:0}.tile{height:40px;background:red}</style>
<div><template shadowrootmode=CLOSED>
<style>:host{display:block;padding-top:20px;background:#f0f}.tile{background:blue;height:40px}::slotted(.light){height:40px;background:green}.fallback{background:aqua;height:40px}</style>
<div class=tile></div><slot name=yes></slot><slot name=yes><div class=fallback></div></slot>
</template><div class=light slot=yes></div><div class=tile slot=missing></div></div>
<div class=tile></div><template><style>.tile{background:black!important}</style></template>"#;
        for mode in [Mode::Disabled, Mode::Live] {
            let mut page = shadow_page(html, mode);
            if mode == Mode::Disabled {
                assert!(page.worker.is_none());
            }
            shadow_colors(
                &mut page,
                360,
                &[
                    (5, [255, 0, 255]),
                    (30, [0, 0, 255]),
                    (70, [0, 128, 0]),
                    (110, [0, 255, 255]),
                    (150, [255, 0, 0]),
                    (190, [255, 255, 255]),
                ],
            );
        }
    }

    #[test]
    fn custom_element_upgrade_changes_layout() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}length-bar{display:block;height:10px;background:green}</style>
<length-bar size="20"></length-bar>
<script>
const log=[],bar=document.querySelector('length-bar');
class LengthBar extends HTMLElement {
  static observedAttributes=['size'];
  constructor(){super();log.push('new')}
  connectedCallback(){log.push('in')}
  disconnectedCallback(){log.push('out')}
  attributeChangedCallback(key,old,value,ns){log.push([key,old,value,ns].join(':'));this.attributeStyleMap.set('width',CSS.px(+value))}
}
const promise=customElements.whenDefined('length-bar');
promise.then(c=>{log.push(c===LengthBar);document.title=log.join('/')});
customElements.define('length-bar',LengthBar);
log.push(bar instanceof LengthBar,customElements.getName(LengthBar),getComputedStyle(bar).width);
bar.remove();bar.setAttribute('size',80);document.body.append(bar);
log.push(getComputedStyle(bar).width);
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(
            page.title,
            "new/size::20:/in/true/length-bar/20px/out/size:20:80:/in/80px/true"
        );
        let image = page.render(360, 300, 1.);
        let at = (5 * 360 + 80) * 4;
        assert_eq!(image[at - 4..at], [0, 128, 0, 255]);
        assert_eq!(image[at..at + 4], [255; 4]);
    }

    #[test]
    fn custom_element_move_preserves_focus() {
        let mut page = shadow_page(
            r#"<!doctype html><body><section></section><article></article>
<script>
const log=[],left=document.querySelector('section'),right=document.querySelector('article');
class Box extends HTMLElement {
  connectedCallback(){log.push('in')}
  disconnectedCallback(){log.push('out')}
}
class Moving extends Box {
  connectedMoveCallback(){log.push(this.parentNode===right?'move':'wrong')}
}
customElements.define('moving-box',Moving);
customElements.define('plain-box',Box);
const child=document.createElement('moving-box'),input=document.createElement('input');
child.append(input);
try{right.moveBefore(child,null)}catch(e){log.push(e.name)}
left.append(child);input.focus();
right.moveBefore(child,null);
log.push(document.activeElement===input);
const second=new Box();
left.append(second);right.moveBefore(second,child);
log.push(right.firstChild===second);
document.title=log.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(
            page.title,
            "HierarchyRequestError/in/move/true/in/out/in/true"
        );
    }

    #[test]
    fn custom_element_shadow_order_and_registration_errors() {
        let mut page = shadow_page(
            r#"<!doctype html><body><script>
const log=[],reg=customElements,host=document.createElement('div'),root=host.attachShadow({mode:'closed'});
root.innerHTML='<my-box title=shadow></my-box>';
host.innerHTML='<my-box title=light></my-box>';
class Box extends HTMLElement {
  constructor(){super();log.push(this.title)}
  static get disabledFeatures(){
    try{reg.define('nested-box',class extends HTMLElement{})}catch(e){log.push(e.name)}
    return [];
  }
}
try{reg.define('my-box',class extends HTMLElement{static get disabledFeatures(){throw new Error("getter")}})}catch(e){log.push(e.message)}
reg.define('my-box', Box);
try{reg.define('dup-box',Box)}catch(e){log.push(e.name)}
log.push(host.firstChild instanceof Box);
reg.upgrade(host);reg.upgrade(host);
log.push(host.firstChild instanceof Box,root.firstChild instanceof Box);
host.innerHTML='<my-box title=detached></my-box>';
reg.whenDefined('font-face').catch(e=>{log.push(e.name);document.title=log.join('/')});
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(
            page.title,
            "getter/NotSupportedError/NotSupportedError/false/shadow/light/true/true/detached/SyntaxError"
        );
    }

    #[test]
    fn custom_element_fragment_reentrant_upgrade() {
        let mut page = shadow_page(
            r#"<!doctype html><body><script>
const log=[];
customElements.define('x-parent',class extends HTMLElement {
  connectedCallback(){const c=this.firstChild;c.remove();this.append(c)}
});
customElements.define('x-child',class extends HTMLElement {
  constructor(){super();log.push('new')}
  connectedCallback(){log.push('in')}
  disconnectedCallback(){log.push('out')}
});
document.body.innerHTML='<x-parent><x-child></x-child></x-parent>';
document.title=log.join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(page.title, "new/in");
    }

    #[test]
    fn custom_element_invalid_constructor_result() {
        let mut page = shadow_page(
            r#"<!doctype html><body><script>
let attempts=0,errors=0;
window.addEventListener('error',e=>{e.preventDefault();errors++});
customElements.define('bad-node',class extends HTMLElement {
  constructor(){attempts++;return new EventTarget()}
});
const item=document.createElement('bad-node');
document.body.append(item);customElements.upgrade(item);
document.title=[attempts,errors,item instanceof HTMLUnknownElement,item.localName].join('/');
</script>"#,
            crate::script::Mode::Virtual,
        );
        crate::script::pump(&mut page, 300).unwrap();
        assert_eq!(page.title, "1/1/true/bad-node");
    }

    #[test]
    fn shadow_reassign_on_closed_root_click_and_restyle() {
        let mut page = shadow_page(
            r#"<!doctype html>
<style>body{margin:0}.tile{background:red;height:40px} #host>.light{height:40px} #host .inside{background:orange!important}</style>
<div id=host><div class=light slot=a></div></div><div class=tile></div>
<script>
const h=document.getElementById("host"), r=h.attachShadow({mode:"closed"});
r.innerHTML='<style>.tile{height:40px;background:blue}::slotted(.light){background:green}.fallback{height:40px;background:aqua}</style><div class="tile inside"></div><slot name=a><div class=fallback></div></slot>';
const target=r.querySelector(".inside"), child=h.firstElementChild;
r.addEventListener("click",e=>{
  if (e.composedPath()[0]!==target || h.shadowRoot!==null || h.childNodes.length!==1) return;
  child.slot="b";
  r.querySelector("style").textContent=".tile{background:lime;height:40px}.fallback{height:40px;background:aqua}";
  document.title=child.parentNode===h?"reassigned":"bad";
});
</script>"#,
            crate::script::Mode::Live,
        );
        shadow_colors(
            &mut page,
            360,
            &[(10, [0, 0, 255]), (50, [0, 128, 0]), (90, [255, 0, 0])],
        );
        page.click(10., 10.);
        assert_eq!(page.title, "reassigned");
        shadow_colors(
            &mut page,
            360,
            &[(10, [0, 255, 0]), (50, [0, 255, 255]), (90, [255, 0, 0])],
        );
    }

    #[test]
    fn shadow_media_rules_and_nested_scopes() {
        let mut page = shadow_page(
            r#"<!doctype html><style>body{margin:0}</style>
<div id=host></div><script>
const a=document.getElementById('host').attachShadow({mode:'open'});
a.innerHTML='<style>.tile{background:red;height:40px}@media(min-width:400px){.tile{background:blue}}</style><div class=tile></div><section></section>';
a.querySelector('section').attachShadow({mode:'closed'}).innerHTML='<style>.tile{height:40px;background:green}</style><div class=tile></div>';
</script>"#,
            crate::script::Mode::Live,
        );
        for (width, top) in [(360, [255, 0, 0]), (480, [0, 0, 255]), (360, [255, 0, 0])] {
            shadow_colors(&mut page, width, &[(10, top), (50, [0, 128, 0])]);
        }
    }

    #[test]
    fn shadow_boarding_pass_round_trip() {
        for (w, h, x, y) in [(840, 605, 678., 340.), (420, 490, 310., 225.)] {
            let mut page = shadow_page(
                include_str!("../examples/shadow.html"),
                crate::script::Mode::Live,
            );
            let outbound = page.render(w, h, 1.);
            assert!(page.title.starts_with("가는 편 · 09:40"));
            page.click(x, y);
            assert!(page.title.starts_with("오는 편 · 17:20"), "{}", page.title);
            let inbound = page.render(w, h, 1.);
            let changes = |rows: std::ops::Range<usize>| {
                let bytes = rows.start * w as usize * 4..rows.end * w as usize * 4;
                outbound[bytes.clone()]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(inbound[bytes].as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count()
            };
            assert!(changes(110..175) > 1000, "canvas");
            assert!(
                changes((y as usize + 35)..(y as usize + 75)) > 100,
                "slotted route"
            );
            page.click(x, y);
            assert!(page.title.starts_with("가는 편 · 09:40"));
            assert!(outbound == page.render(w, h, 1.), "round trip at {w}");
        }
    }

    #[test]
    fn shadow_slot_fallback_wpt_pixels() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("script/tests/upstream/dom-shadow-paint");
        let names = (1..=8)
            .map(|i| format!("slot-fallback-content-{i:03}"))
            .chain([
                "manual-slot-assignment-no-wrong-unassign".to_owned(),
                "imperative-slot-layout-invalidation-001".to_owned(),
            ]);
        for name in names {
            let render = |suffix: &str| {
                let html =
                    std::fs::read_to_string(folder.join(format!("{name}{suffix}.html"))).unwrap();
                let mut page = shadow_page(&html, crate::script::Mode::Live);
                page.render(600, 400, 1.)
            };
            let reference = render("-ref");
            let actual = render("");
            let different = actual
                .as_chunks::<4>()
                .0
                .iter()
                .zip(reference.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(different, 0, "{name}");
        }
    }

    #[test]
    fn form_click_validates_and_uses_the_final_entry_list() {
        let mut page = Page::parse(
            r#"<!doctype html>
        <style>
        body{margin:0} input,button,span{display:block;box-sizing:border-box;width:200px;height:55px;margin:0;border:0;padding:0;appearance:none}
        input:indeterminate{background:#667788}input:checked{background:#123456}
        </style>
        <form action="/unused">
        <input type=checkbox required name=ok value="yes">
        <button name=act value=go formaction="/send?old=1#done"><span>Send</span></button>
        <input type=hidden name=k value="one">
        <input type=hidden name=k value="two">
        </form>
        <script>
        const f=document.querySelector("form"),box=f.elements[0],b=f.elements[1];
        box.indeterminate=true;
        box.oninvalid=()=>document.title="invalid";
        let calls=0;
        f.onsubmit=e=>{
            document.title=e.submitter===b ? "submit" : "bad button";
            if(++calls===1)e.preventDefault();
        };
        f.onformdata=e=>{
            e.formData.append("a b","한\n글");
            document.title="ready";
        };
        </script>"#,
            "https://example.test/form",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(400, 240, 1., Default::default()),
            Default::default(),
        );
        let sample = |page: &mut Page| {
            let frame = page.render(400, 240, 1.);
            let at = (20 * 400 + 160) * 4;
            frame[at..at + 3].to_vec()
        };
        assert_eq!(sample(&mut page), [102, 119, 136]);
        assert_eq!(page.click(50., 75.), None);
        assert_eq!(page.title, "invalid");
        page.click(25., 25.);
        assert_eq!(sample(&mut page), [18, 52, 86]);
        assert_eq!(page.click(50., 75.), None);
        assert_eq!(page.title, "submit");
        assert_eq!(
            page.click(50., 75.).as_deref(),
            Some(
                "https://example.test/send?ok=yes&act=go&k=one&k=two&a+b=%ED%95%9C%0D%0A%EA%B8%80#done"
            )
        );
        assert_eq!(page.title, "ready");
    }

    #[test]
    fn form_enter_uses_edited_value_and_default_submitter() {
        let mut page = Page::parse(
            r#"<!doctype html>
        <style>body{margin:0} input{width:220px;height:50px}</style>
        <form action="/search"><input required name=q><button name=source value=local>Search</button></form>
        <script>
        const f=document.querySelector("form");
        f.elements[0].oninput=e=>document.title=e.target.value;
        </script>"#,
            "https://example.test/form",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(400, 240, 1., Default::default()),
            Default::default(),
        );
        page.render(400, 240, 1.);
        page.click(25., 25.);
        use xkeysym::Keysym as K;
        assert_eq!(page.input_key(K::Return, false), None);
        page.input_key(K::a, false);
        page.input_key(K::space, false);
        page.input_key(K::b, false);
        assert_eq!(page.title, "a b");
        assert_eq!(
            page.input_key(K::Return, false).as_deref(),
            Some("https://example.test/search?q=a+b&source=local")
        );
    }

    #[test]
    fn palette_selects_live_options_and_resets_the_preview() {
        let mut page = Page::parse(
            include_str!("../examples/palette.html"),
            "https://example.test/",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(840, 560, 1., Default::default()),
            Default::default(),
        );
        let verify = |p: &mut Page, index: usize, ink: &str, sky: [u8; 3]| {
            let frame = p.render(840, 560, 1.);
            assert!(p.text().contains(ink), "{}", p.text());
            let pixel = |x, y| {
                let i: usize = (y * 840 + x) * 4;
                &frame[i..i + 3]
            };
            assert_eq!(pixel(100usize, 140usize), sky);
            for i in 0..3 {
                assert_eq!(
                    pixel(730, 225 + i * 55),
                    if i == index {
                        [33, 53, 54]
                    } else {
                        [250, 249, 244]
                    }
                );
            }
        };
        verify(&mut page, 0, "FD7950", [253, 121, 80]);
        page.click(590., 434.);
        verify(&mut page, 1, "95D9BE", [149, 217, 190]);
        page.click(623., 337.);
        verify(&mut page, 2, "A099EF", [160, 153, 239]);
        page.click(754., 435.);
        verify(&mut page, 0, "FD7950", [253, 121, 80]);
    }

    #[test]
    fn observer_demo_updates_range_pixels_and_record_list_on_click() {
        let mut page = Page::parse(
            include_str!("../examples/mutations.html"),
            "https://example.test/",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(840, 590, 1., Default::default()),
            Default::default(),
        );
        let render = |p: &mut Page, color: [u8; 3]| {
            let frame = p.render(840, 590, 1.);
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter(|(_, pixel)| pixel[..3] == color)
                .map(|(i, _)| i % 840)
                .min()
                .expect("missing highlight")
        };
        let yellow = [255, 222, 131];
        let mint = [158, 228, 203];
        let initial = render(&mut page, yellow);
        assert!(page.text().contains("누적 6건"));
        page.click(225., 291.);
        assert_eq!(render(&mut page, mint), initial);
        assert!(page.text().contains("강조색을 민트색으로 변경"));
        page.click(115., 291.);
        assert!(render(&mut page, mint) < initial);
        assert!(page.text().contains("‘창가에’에 강조 표시"));
        page.click(713., 291.);
        assert_eq!(render(&mut page, yellow), initial);
        assert!(page.text().contains("누적 6건"));
    }

    #[test]
    fn dynamic_subtree_keeps_handlers_and_moves_pixels_between_parents() {
        let html = r#"<!doctype html><style>
          body{margin:0}section{height:60px}button{display:block;width:120px;height:50px;border:0}
          #left button{background:red}#right .moved{background:blue}
          </style><section id="left">old</section><section id="right"></section>
          <script>
          const a=document.getElementById("left"), b=document.getElementById("right");
          const part=new DocumentFragment(), btn=document.createElement("button");
          btn.id="go";
          btn.append("go",document.createComment("skip"),"!");
          part.append(btn);
          a.replaceChildren(part);
          let log=[];
          btn.onclick=()=>{
            log.push(btn.parentElement.id);
            if(btn.parentElement===a){
              btn.className="moved";
              b.prepend(btn);
            }else{
              btn.remove();
              b.textContent="done";
            }
          };
          for(const p of [a,b])p.onclick=e=>{
            if(e.target===btn && e.isTrusted)log.push(p.id);
            document.title=log.join("/");
          };
          document.title=[a.textContent,part.childNodes.length,btn.isConnected].join("/");
          </script>"#;
        let mut page = Page::parse(
            html,
            "https://example.test/",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(300, 180, 1., Default::default()),
            Default::default(),
        );
        let pixel = |page: &mut Page, y: usize| {
            let buf = page.render(300, 180, 1.);
            let offset = (y * 300 + 10) * 4;
            buf[offset..offset + 3].to_vec()
        };
        assert_eq!(page.title, "go!/0/true");
        assert_eq!(pixel(&mut page, 10), [255, 0, 0]);
        page.click(10., 10.);
        assert_eq!(page.title, "left/left");
        assert_eq!(pixel(&mut page, 70), [0, 0, 255]);
        assert_ne!(pixel(&mut page, 10), [255, 0, 0]);
        page.click(10., 70.);
        assert_eq!(page.title, "left/left/right/right");
        assert_ne!(pixel(&mut page, 70), [0, 0, 255]);
        assert_eq!(page.text().trim(), "done");
    }

    #[test]
    fn hit_testing_dispatches_once_and_only_canceled_clicks_block_links() {
        let html = r#"<!doctype html><style>body{margin:0}a,span{display:block;width:210px;height:60px}</style>
            <a id="link" href="/next"><span id="inside">Open</span></a>
            <a href="/blocked" onclick="return false">Cancel</a>
            <script>
                const link=document.getElementById('link');
                let log=[];
                window.addEventListener('click', e => {
                    if (e.isTrusted && e.composed && e.cancelable) log.push(e.target.id);
                },true);
                link.addEventListener('click',e=>{
                    if (e.eventPhase===3 && e.composedPath()[1]===link) e.preventDefault();
                },{once:true});
                document.addEventListener('click',e=>{
                    log.push(e.defaultPrevented?'blocked':'allowed');
                    document.title=log.join('/');
                });
            </script>"#;
        let mut page = Page::parse(
            html,
            "https://example.test/home",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(400, 300, 1., Default::default()),
            Default::default(),
        );
        page.render(400, 300, 1.);
        assert_eq!(page.click(18., 20.), None);
        assert_eq!(page.title, "inside/blocked");
        assert_eq!(
            page.click(18., 20.).as_deref(),
            Some("https://example.test/next")
        );
        assert_eq!(page.title, "inside/blocked/inside/allowed");
        assert_eq!(page.click(18., 90.), None);
        assert_eq!(page.title, "inside/blocked/inside/allowed//blocked");
    }

    #[test]
    fn css_media_and_script_agree_across_resize_and_zoom() {
        use std::time::{Duration, Instant};
        // Compare two painted strips. The first is controlled only by Stylo,
        // the second only by the JS matchMedia listener in the worker.
        let html = r#"<!doctype html>
          <style>body{margin:0}div{height:20px;background:red}
          @media screen and (min-width:600px) and (max-resolution:1.5dppx){#css{background:blue}}</style>
          <div id="css"></div><div id="js"></div>
          <script>
            let count=0;
            let m=matchMedia('screen and (min-width:600px) and (max-resolution:1.5dppx)');
            function update() {
                document.getElementById('js').style.backgroundColor=m.matches?'blue':'red';
                document.title=String(++count);
            }
            m.onchange=update;
            update();
          </script>"#;
        let mut page = Page::parse(
            html,
            "about:blank",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Live,
            Viewport::new(480, 320, 1., Default::default()),
            Default::default(),
        );
        for (w, zoom, expected, count) in [
            (480, 1., [255, 0, 0], "1"),
            (600, 1., [0, 0, 255], "2"),
            (830, 1., [0, 0, 255], "2"),
            (1320, 2., [255, 0, 0], "3"),
            (1320, 1.5, [0, 0, 255], "4"),
            (480, 1., [255, 0, 0], "5"),
        ] {
            page.render(w, 320, zoom);
            let start = Instant::now();
            while page.worker.as_ref().unwrap().delay().is_some() {
                assert!(start.elapsed() < Duration::from_secs(3));
                page.poll_scripts();
                std::thread::sleep(Duration::from_millis(1));
            }
            let pixels = page.render(w, 320, zoom);
            assert_eq!(page.title, count, "{w} {zoom}");
            for y in [5, 25] {
                let offset = 4 * w as usize * (y as f32 * zoom) as usize;
                assert_eq!(pixels[offset..offset + 3], expected, "{w} {zoom} at {y}");
            }
        }
    }

    #[test]
    fn picture_reselects_on_resize_and_zoom() {
        fn tile(color: &str) -> String {
            format!(
                "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='32'%20height='32'%3E%3Crect%20width='32'%20height='32'%20fill='{color}'/%3E%3C/svg%3E"
            )
        }
        let wide = tile("blue");
        let narrow = tile("red");
        let html = format!(
            r#"<!doctype html><style>body{{margin:0}}img{{display:block}}</style>
            <picture><source media="(min-width: 600px)" srcset="{wide}">
            <img src="{narrow}"></picture>"#
        );
        let mut page = Page::parse(
            &html,
            "about:blank",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Disabled,
            Viewport::new(480, 320, 1., Default::default()),
            Default::default(),
        );
        let id = page.doc.query_selector("img").unwrap().unwrap();
        for (w, zoom, url, color) in [
            (480, 1., &narrow, [255, 0, 0]),
            (800, 1., &wide, [0, 0, 255]),
            (800, 2., &narrow, [255, 0, 0]),
            (800, 1., &wide, [0, 0, 255]),
        ] {
            let pixels = page.render(w, 320, zoom);
            assert_eq!(&page.images.current[&id].url, url);
            assert_eq!(
                page.doc
                    .get_node(id)
                    .unwrap()
                    .attr(web_atoms::LocalName::from("src")),
                Some(narrow.as_str())
            );
            let offset = 4 * (w as usize * 12 + 12);
            assert_eq!(&pixels[offset..offset + 3], color, "width {w} zoom {zoom}");
        }
    }

    #[test]
    fn zoom_out_reuses_a_loaded_high_density_candidate() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            time::{Duration, Instant},
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let base = format!("http://{}/", server.local_addr().unwrap());
        let mut page = Page::parse(
            r#"<img src="low.svg" srcset="high.svg 2x">"#,
            &base,
            &fonts(),
            Some(crate::network::Client::new().resources()),
            crate::script::Mode::Disabled,
            Viewport::new(640, 320, 2., Default::default()),
            Default::default(),
        );
        let begin = Instant::now();
        let mut stream = loop {
            if let Ok((stream, _)) = server.accept() {
                break stream;
            }
            assert!(begin.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(1));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut headers = BufReader::new(&stream).lines();
        assert!(
            headers
                .next()
                .unwrap()
                .unwrap()
                .starts_with("GET /high.svg ")
        );
        for line in headers {
            if line.unwrap().is_empty() {
                break;
            }
        }
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="blue"/></svg>"#;
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",svg.len(),svg).unwrap();
        drop(stream);
        while page.images.pending() {
            page.poll_scripts();
            assert!(begin.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        let pixels = page.render(640, 320, 0.5);
        let id = page.doc.query_selector("img").unwrap().unwrap();
        assert_eq!(page.images.current[&id].url, format!("{base}high.svg"));
        assert!(!page.images.pending());
        assert_eq!(
            page.images.current[&id].natural_size(&page.doc, id),
            (20, 20)
        );
        let offset = 4 * (640 * 15 + 15);
        assert_eq!(&pixels[offset..offset + 3], [0, 0, 255]);
    }
}
