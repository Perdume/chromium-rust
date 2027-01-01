use crate::network::Resources;
use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{DocumentConfig, NodeId};
use blitz_html::{HtmlDocument, HtmlProvider};
use blitz_traits::shell::Viewport;
use parley::{
    FontContext,
    fontique::{Blob, GenericFamily},
};
use std::sync::Arc;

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
    pub doc: HtmlDocument,
    pub title: String,
    pub internal: bool,
    pub scripts: bool,
    pub worker: Option<crate::script::Worker>,
}
impl Page {
    pub fn parse(
        source: &str,
        url: &str,
        fonts: &FontContext,
        net: Option<Arc<Resources>>,
        scripts: bool,
    ) -> Self {
        let internal = net.is_none();
        let cfg = DocumentConfig {
            viewport: Some(Viewport::new(1200, 720, 1., Default::default())),
            base_url: Some(url.into()),
            font_ctx: Some(fonts.clone()),
            net_provider: net.map(|n| n as Arc<dyn blitz_traits::net::NetProvider>),
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            ..Default::default()
        };
        let doc = HtmlDocument::from_html(source, cfg);
        let title = doc
            .find_title_node()
            .map(|n| n.text_content())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| url.to_string());
        let mut page = Self {
            doc,
            title,
            internal,
            scripts,
            worker: None,
        };
        if scripts {
            let code: Vec<_> = page
                .doc
                .query_selector_all("script:not([src])")
                .unwrap_or_default()
                .iter()
                .filter_map(|&id| {
                    let node = page.doc.get_node(id)?;
                    let typ = node
                        .element_data()?
                        .attr(web_atoms::LocalName::from("type"))
                        .unwrap_or("");
                    matches!(typ, "" | "text/javascript" | "application/javascript")
                        .then(|| node.text_content())
                })
                .collect();
            if !code.is_empty() {
                crate::script::evaluate(&mut page, code, None);
            }
        }
        page
    }
    pub fn render(&mut self, w: u32, h: u32, zoom: f32) -> Vec<u8> {
        let mut viewport = Viewport::new(w, h, 1., Default::default());
        viewport.zoom = zoom;
        if self.doc.viewport() != &viewport {
            self.doc.set_viewport(viewport);
        }
        self.doc.resolve_at_frame_time();
        let mut buffer = Vec::new();
        VelloCpuImageRenderer::new(w, h).render_to_vec(
            |scene| {
                blitz_paint::paint_scene(scene, &mut self.doc, 1., w, h, 0, 0);
            },
            &mut buffer,
        );
        for pixel in buffer.as_chunks_mut::<4>().0 {
            let background = 255 - pixel[3];
            for v in &mut pixel[..3] {
                *v = v.saturating_add(background);
            }
            pixel[3] = 255;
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
            return self.form_url(id);
        }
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
        None
    }
    pub fn replace_text(&mut self, id: NodeId, value: &str) {
        if self.doc.get_node(id).is_none() {
            return;
        }
        let mut dom = self.doc.mutate();
        dom.remove_and_drop_all_children(id);
        let text = dom.create_text_node(value);
        dom.append_children(id, &[text]);
    }
    pub fn click(&mut self, x: f32, y: f32) -> Option<String> {
        self.doc.clear_focus();
        let scale = self.doc.viewport().scale();
        let mut id = self.doc.element_from_point(x / scale, y / scale)?;
        loop {
            let node = self.doc.get_node(id)?;
            if let Some(el) = node.element_data() {
                if self.internal
                    && let Some(action) = el.attr(web_atoms::LocalName::from("data-action"))
                {
                    return Some(action.to_string());
                }
                let inline = el.attr(web_atoms::LocalName::from("onclick"));
                if self.scripts
                    && (inline.is_some() || self.worker.as_ref().is_some_and(|w| w.listens(id)))
                {
                    let code = inline.unwrap_or_default().to_owned();
                    crate::script::evaluate(self, Vec::new(), Some((id, code)));
                    return None;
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
                    return self.form_url(id);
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
            id = node.parent?;
        }
    }
}
