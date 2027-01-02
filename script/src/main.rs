mod blob;
mod css;
mod events;
mod fetch;
mod modules;
mod pair_iterable;
mod sequence;
use events::{emit as dispatch, report as report_exception};
mod media;
mod numbers;
mod timers;
mod uri;
mod wasm_memory;
mod web_url;
// Scripts cannot open files, sockets, processes or native modules directly.
use boa_engine::{
    Context, JsResult, JsString, JsValue, js_string,
    object::JsObject,
    property::{Attribute, PropertyDescriptor},
};
use serde_json::{Value, json};
use std::{cell::RefCell, io, rc::Rc};

// Keep lexical bindings, element identity and callbacks alive for this document only.
struct Realm {
    cx: Context,
    doc: JsObject,
    nodes: Rc<RefCell<Vec<JsObject>>>,
    fonts: Rc<RefCell<events::dom::fonts::Layout>>,
    inline: std::collections::HashMap<u64, modules::Inline>,
}

impl Realm {
    fn new(data: &Value) -> JsResult<Self> {
        let mut cx = timers::context(data["virtualTime"] == true)?;
        if data["testGc"] == true && data["virtualTime"] == true {
            cx.register_global_builtin_callable(
                js_string!("gc"),
                0,
                boa_engine::NativeFunction::from_fn_ptr(|_, _, _| {
                    boa_gc::force_collect();
                    Ok(JsValue::undefined())
                }),
            )?;
        }
        events::install(&mut cx)?;
        media::install(&mut cx)?;
        css::install(&mut cx, data["cssQueries"] == true)?;
        events::dom::cssom::install(&data["cssProperties"], &mut cx)?;
        uri::install(&mut cx)?;
        // Blink NavigatorBase::platform for the reduced Linux desktop UA.
        let navigator = boa_engine::object::ObjectInitializer::new(&mut cx)
            .property(
                js_string!("userAgent"),
                boa_engine::JsString::from(data["userAgent"].as_str().unwrap_or_default()),
                Attribute::ENUMERABLE,
            )
            .property(
                js_string!("platform"),
                js_string!("Linux x86_64"),
                Attribute::ENUMERABLE,
            )
            .property(
                boa_engine::JsSymbol::to_string_tag(),
                js_string!("Navigator"),
                Attribute::CONFIGURABLE,
            )
            .build();
        cx.register_global_property(
            js_string!("navigator"),
            navigator,
            Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
        )?;
        // This document has no cross-origin isolation mechanism.
        cx.register_global_property(
            js_string!("crossOriginIsolated"),
            false,
            Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
        )?;
        wasm_memory::install(&mut cx)?;
        blob::install(&mut cx)?;
        web_url::install(&mut cx)?;
        fetch::install(&mut cx)?;
        numbers::install(&mut cx)?;
        cx.runtime_limits_mut().set_loop_iteration_limit(150_000);
        cx.runtime_limits_mut().set_recursion_limit(96);
        let elements = events::elements(data, &mut cx)?;
        let title = JsString::from(data["title"].as_str().unwrap_or_default());
        let timeline = timers::frames::timeline(&mut cx);
        let visible = data["visible"] != false;
        timers::frames::set_visible(&mut cx, visible);
        let location = web_url::location(
            data["documentUrl"].as_str().unwrap_or("about:blank"),
            &mut cx,
        )?;
        // Window.origin is replaceable. The network initiator stays in the browser.
        let origin = location.get(js_string!("origin"), &mut cx)?;
        cx.register_global_property(js_string!("origin"), origin, Attribute::all())?;
        cx.register_global_property(
            js_string!("location"),
            location.clone(),
            Attribute::ENUMERABLE,
        )?;
        let doc = events::document(&mut cx)
            .property(js_string!("location"), location, Attribute::ENUMERABLE)
            .property(js_string!("timeline"), timeline, Attribute::ENUMERABLE)
            .property(js_string!("hidden"), !visible, Attribute::CONFIGURABLE)
            .property(
                js_string!("visibilityState"),
                if visible {
                    js_string!("visible")
                } else {
                    js_string!("hidden")
                },
                Attribute::CONFIGURABLE,
            )
            .property(js_string!("title"), title, Attribute::all())
            .build();
        events::connect(data, &elements, &doc, &mut cx)?;
        let nodes = Rc::new(RefCell::new(elements));
        let fonts = Rc::new(RefCell::new(events::dom::fonts::Layout::default()));
        events::dom::fonts::install(&doc, &mut cx, data["awaitWindowLoad"] == true)?;
        if data["layoutFonts"] == true {
            cx.insert_data(events::dom::fonts::Host {
                nodes: nodes.clone(),
                fonts: fonts.clone(),
            });
        }
        doc.define_property_or_throw(
            js_string!("readyState"),
            PropertyDescriptor::builder()
                .value(js_string!("loading"))
                .configurable(true),
            &mut cx,
        )?;
        cx.register_global_property(js_string!("document"), doc.clone(), Attribute::empty())?;
        for name in [
            js_string!("window"),
            js_string!("self"),
            js_string!("parent"),
            js_string!("top"),
        ] {
            cx.register_global_property(name, cx.global_object(), Attribute::empty())?;
        }
        Ok(Self {
            cx,
            doc,
            nodes,
            fonts,
            inline: Default::default(),
        })
    }
    fn execute(&mut self, data: &Value) -> JsResult<()> {
        // Refresh the host's viewport and current image candidates before
        // dispatching callbacks so a zoom/resize preserves element identity.
        let cx = &mut self.cx;
        timers::frames::task_start(cx);
        events::dom::cssom::invalidate(cx);
        modules::init(data, cx);
        fetch::receive(data, cx)?;
        if data["fetchResult"].is_object() {
            // Body consumers may queue tasks while another response is
            // pending. Service ready work between chunks, not just at EOF.
            modules::checkpoint(cx)?;
            if timers::next_delay(cx) == Some(0) {
                timers::pump(cx, 0)?;
            }
        }
        if data["parse"].is_object() {
            events::dom::resume(&data["parse"], &mut self.nodes.borrow_mut(), &self.doc, cx)?;
        }
        if let Some(visible) = data["visible"].as_bool()
            && timers::frames::set_visible(cx, visible)
        {
            let state = if visible {
                js_string!("visible")
            } else {
                js_string!("hidden")
            };
            for (key, value) in [
                (js_string!("hidden"), JsValue::from(!visible)),
                (js_string!("visibilityState"), state.into()),
            ] {
                self.doc.define_property_or_throw(
                    key,
                    PropertyDescriptor::builder()
                        .value(value)
                        .configurable(true),
                    cx,
                )?;
            }
            for name in ["visibilitychange", "webkitvisibilitychange"] {
                dispatch(&self.doc, &self.doc, name, cx)?;
            }
            modules::checkpoint(cx)?;
        }
        if let (Some(w), Some(h), Some(scale)) = (
            data["viewport"][0].as_f64(),
            data["viewport"][1].as_f64(),
            data["viewport"][2].as_f64(),
        ) {
            media::update(
                cx,
                blink_media::Media {
                    width: w as f32,
                    height: h as f32,
                    dpr: scale as f32,
                },
            );
            for (name, value) in [
                ("innerWidth", w.round()),
                ("innerHeight", h.round()),
                ("devicePixelRatio", scale),
            ] {
                cx.global_object()
                    .set(JsString::from(name), value, false, cx)?;
            }
        }
        for pair in data["images"].as_array().into_iter().flatten() {
            if let Some(index) = pair[0].as_u64()
                && let Some(node) = self.nodes.borrow().get(index as usize).cloned()
                && let Some(src) = pair[1].as_str()
            {
                events::dom::pictures::selected(
                    &node,
                    src,
                    pair[2].as_str(),
                    pair[5] == true,
                    pair[3].as_u64().unwrap_or_default() as u32,
                    pair[4].as_u64().unwrap_or_default() as u32,
                    cx,
                )?;
            }
        }
        // HTMLParserScriptRunner::ProcessScriptElementInternal performs
        // the microtask checkpoint before preparing the next classic.
        if data["parse"].is_object() {
            modules::checkpoint(cx)?;
        }
        for item in data["scripts"].as_array().into_iter().flatten() {
            if let Some(phase) = item["phase"].as_str() {
                let cx = &mut self.cx;
                let window = cx.global_object();
                match phase {
                    "DOMContentLoaded" => {
                        dispatch(&self.doc, &self.doc, phase, cx)?;
                    }
                    "interactive" | "complete" => {
                        if phase == "complete" {
                            timers::before_complete(cx)?;
                        }
                        self.doc.define_property_or_throw(
                            js_string!("readyState"),
                            PropertyDescriptor::builder()
                                .value(JsString::from(phase))
                                .configurable(true),
                            cx,
                        )?;
                        dispatch(&self.doc, &self.doc, "readystatechange", cx)?;
                        if phase == "complete" {
                            modules::checkpoint(cx)?;
                            dispatch(&self.doc, &window, "load", cx)?;
                            events::dom::fonts::window_loaded(cx);
                        }
                    }
                    _ => {}
                }
            } else {
                let script = item["at"]
                    .as_u64()
                    .and_then(|i| self.nodes.borrow().get(i as usize).cloned());
                let script = script.as_ref();
                let base = modules::base(&self.cx);
                let line = item["line"].as_u64().unwrap_or(1) as u32;
                let url = item["base"].as_str().unwrap_or(&base);
                if let Some(id) = item["prepareInline"].as_u64() {
                    let source = item["code"].as_str().unwrap_or_default();
                    self.inline
                        .insert(id, modules::prepare_inline(source, url, line, &mut self.cx));
                } else if item["importmap"] == true {
                    if let Some(source) = item["code"].as_str() {
                        modules::register_map(source, url, &mut self.cx);
                    } else if let Some(script) = script {
                        modules::enqueue(
                            &self.doc,
                            script,
                            modules::ScriptType::ImportMapError,
                            String::new(),
                            None,
                            &self.cx,
                        );
                    }
                } else if item["module"] == true {
                    let options = modules::Options::new(
                        item["crossorigin"].as_str(),
                        item["referrerpolicy"].as_str().map(str::to_owned),
                    );
                    if item["external"] == true {
                        modules::start(
                            None,
                            item["url"].as_str().unwrap_or_default(),
                            script,
                            item["integrity"].as_str(),
                            options,
                            &mut self.cx,
                        );
                    } else if let Some(id) = item["inline"].as_u64()
                        && let Some(prepared) = self.inline.remove(&id)
                    {
                        modules::start(Some(prepared), url, script, None, options, &mut self.cx);
                    }
                } else if item["external"] == true {
                    let event = if let Some(code) = item["code"].as_str() {
                        if let Some(origin) = modules::ClassicOrigin::from_reply(item) {
                            events::dom::external(
                                &self.doc,
                                script,
                                code,
                                url,
                                origin,
                                &mut self.cx,
                            );
                        } else {
                            events::dom::execute(&self.doc, script, code, url, line, &mut self.cx);
                        }
                        events::rejections::microtask_checkpoint(&mut self.cx)?;
                        "load"
                    } else {
                        "error"
                    };
                    if let Some(script) = script {
                        dispatch(script, script, event, &mut self.cx)?;
                    }
                } else if let Some(source) = item.as_str().or_else(|| item["code"].as_str()) {
                    events::dom::execute(&self.doc, script, source, url, line, &mut self.cx);
                }
            }
            modules::checkpoint(&mut self.cx)?;
        }
        Ok(())
    }
    fn click(&mut self, i: usize) -> JsResult<bool> {
        events::dom::cssom::invalidate(&self.cx);
        let target = self.nodes.borrow().get(i).cloned();
        match target {
            Some(node) => events::click(&node, true, &mut self.cx),
            None => Ok(true),
        }
    }
    fn snapshot(&mut self) -> JsResult<Value> {
        let cx = &mut self.cx;
        events::animations::tick(cx)?;
        modules::checkpoint(cx)?;
        let title = self
            .doc
            .get(js_string!("title"), cx)?
            .to_string(cx)?
            .to_std_string_escaped();
        let nodes = events::dom::snapshot(&self.doc, &mut self.nodes.borrow_mut(), cx, false)?;
        // A detached effect can still have a completion deadline. Without
        // the animation pump the manual clock only advances for JS timers.
        let (animation_delay, sampled) = events::animations::schedule(cx);
        let mut effects = sampled
            || animation_delay.is_some()
            || events::listens_for_effects(&self.doc, cx)
            || events::listens_for_effects(&cx.global_object(), cx);
        let mut clicks = Vec::new();
        for (idx, node) in self.nodes.borrow().iter().enumerate() {
            effects = effects || events::listens_for_effects(node, cx);
            if events::listens(node, cx)
                || events::dom::listens_in_shadow(node, cx)
                || events::dom::activates_form(node)
            {
                clicks.push(idx);
            }
        }
        let global_click =
            events::listens(&self.doc, cx) || events::listens(&cx.global_object(), cx);
        let next_wake = timers::next_delay(cx)
            .into_iter()
            .chain(animation_delay)
            .min();
        Ok(
            json!({"effects":effects,"sampled":sampled,"activeFetches":fetch::active(cx),"fetches":fetch::outgoing(cx),"title":title,"nodes":nodes,"clicks":clicks,"globalClick":global_click,"nextWakeUs":next_wake,"virtualUs":timers::virtual_elapsed(cx)}),
        )
    }
}

#[cfg(test)]
fn evaluate(data: Value) -> JsResult<Value> {
    let mut realm = Realm::new(&data)?;
    realm.execute(&data)?;
    realm.snapshot()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    for (key, limit) in [(Resource::Cpu, 2), (Resource::As, 512 * 1024 * 1024)] {
        setrlimit(
            key,
            Rlimit {
                current: Some(limit),
                maximum: Some(limit),
            },
        )?;
    }
    let mut realm: Option<Realm> = None;
    loop {
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            break;
        }
        let data: Value = serde_json::from_str(&line)?;
        if realm.is_none() {
            realm = Some(Realm::new(&data).map_err(|e| e.to_string())?);
        }
        let page = realm.as_mut().unwrap();
        page.fonts
            .borrow_mut()
            .request(&data, &mut page.cx)
            .map_err(|e| e.to_string())?;
        if let Some(us) = data["frameUs"].as_u64() {
            timers::sample_frame(&page.cx, us);
        }
        page.execute(&data).map_err(|e| e.to_string())?;
        for row in data["effects"].as_array().into_iter().flatten() {
            let index = row[0].as_u64().ok_or("invalid CSS event target")?;
            let node = page.nodes.borrow().get(index as usize).cloned();
            if let Some(node) = node {
                events::effect(
                    &node,
                    row[1].as_str().ok_or("invalid CSS event")?,
                    row[2].as_str().ok_or("invalid CSS name")?,
                    row[3].as_f64().ok_or("invalid CSS time")?,
                    row[4].as_str().ok_or("invalid pseudo element")?,
                    &mut page.cx,
                )
                .map_err(|e| e.to_string())?;
                modules::checkpoint(&mut page.cx).map_err(|e| e.to_string())?;
            }
        }
        if let Some(index) = data["control"].as_u64() {
            let node = page
                .nodes
                .borrow()
                .get(index as usize)
                .cloned()
                .ok_or("unknown control")?;
            if let Some(text) = data["edited"].as_str() {
                events::dom::edit_value(&node, text, &mut page.cx).map_err(|e| e.to_string())?;
            }
            if data["enter"] == true {
                events::dom::implicit_submit(&node, &mut page.cx).map_err(|e| e.to_string())?;
            }
        }
        let allowed = match data["click"].as_u64() {
            Some(index) => page.click(index as usize).map_err(|e| e.to_string())?,
            None => true,
        };
        if let Some(budget) = data["pumpMs"].as_u64() {
            timers::pump(&mut page.cx, budget.try_into()?).map_err(|e| e.to_string())?;
        }
        let mut output = page.snapshot().map_err(|e| e.to_string())?;
        let files = page
            .fonts
            .borrow_mut()
            .snapshot(&mut output, &mut page.cx)
            .map_err(|e| e.to_string())?;
        output["clickAllowed"] = json!(allowed);
        if let Some(get) = events::take_form_get(&mut page.cx) {
            output["formGet"] = json!(get);
        }
        let serialized = serde_json::to_vec(&output)?;
        if serialized.len() > 8_000_000 {
            return Err("output too large".into());
        }
        events::dom::fonts::write_frame(&mut io::stdout().lock(), &serialized, &files)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dom_string_comparisons_use_complete_code_units() {
        use boa_engine::JsStr;
        for byte in 0..=255u8 {
            let s = char::from(byte).to_string();
            assert_eq!(JsStr::latin1(&[byte]), s.as_str());
            assert_eq!(JsStr::utf16(&[u16::from(byte)]), s.as_str());
        }
        assert_ne!(JsStr::latin1(&[0xc3, 0x87]), "Ç");
        assert_ne!(JsStr::utf16(&[65, 0xd800]), "A");
        assert_ne!(JsStr::utf16(&[65]), "A한");
        assert_ne!(JsStr::utf16(&[0]), "");
        assert_eq!(JsStr::utf16(&[0xd83c, 0xdf34]), "🌴");
    }

    #[test]
    fn nested_callback_throw_preserves_caller() {
        let input = json!({"virtualTime":true,"nodes":[],"selectors":{},"scripts":[r#"
            const expected = new Error("size failed");
            function nested() { throw expected }
            function compute() { return nested() }
            const writer = new WritableStream({}, {size() { return compute() }}).getWriter();
            function check(left, result, right) {
                result.catch(e => { document.title = [left, e === expected, right].join("/") });
            }
            check("left", writer.write("x"), "right");
        "#,{"phase":"complete"}],"pumpMs":10});
        assert_eq!(evaluate(input).unwrap()["title"], "left/true/right");
    }

    #[test]
    fn reads_and_updates_an_element() {
        let result=evaluate(json!({
            "selectors":{"#answer":0}, "nodes":[{"id":"answer","textContent":"hello","style":{}}],
            "scripts":["document.title = document.getElementById('answer').textContent.toUpperCase()",
                       "document.querySelector('#answer').textContent = String(6 * 7)"]
        })).unwrap();
        assert_eq!(result["title"], "HELLO");
        assert_eq!(result["nodes"][0]["children"][0], "42");
    }
    #[test]
    fn click_preserves_bindings_and_element_identity() {
        let input = json!({"selectors":{"#btn":0}, "nodes":[{"id":"btn","textContent":"0","style":{}}],
            "onclick":["document.title = this.textContent"],
            "scripts":["let n = 11; const btn = document.querySelector('#btn'); btn.addEventListener('click', e => { if (e.target === btn) btn.textContent = String(++n) })"]});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        assert_eq!(page.snapshot().unwrap()["clicks"], json!([0]));
        page.click(0).unwrap();
        assert_eq!(page.snapshot().unwrap()["nodes"][0]["children"][0], "12");
        page.click(0).unwrap();
        let result = page.snapshot().unwrap();
        assert_eq!(result["title"], "12");
        assert_eq!(result["nodes"][0]["children"][0], "13");
    }
    #[test]
    fn click_can_restart_timer_after_an_initial_run() {
        let input = json!({"virtualTime":true, "nodes":[{"id":"btn","textContent":"0","style":{}}],
            "selectors":{"#btn":0},
            "scripts":["let n = 0; const btn = document.getElementById('btn'); btn.onclick = () => setTimeout(() => btn.textContent = String(++n), 10)"]});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        for i in 1..=2 {
            page.click(0).unwrap();
            let snapshot = page.snapshot().unwrap();
            assert_eq!(snapshot["nextWakeUs"], 10_000);
            assert_eq!(snapshot["nodes"][0]["children"][0], (i - 1).to_string());
            timers::pump(&mut page.cx, i * 10).unwrap();
            assert_eq!(
                page.snapshot().unwrap()["nodes"][0]["children"][0],
                i.to_string()
            );
        }
    }
    #[test]
    fn fetch_reply_after_abort_is_ignored() {
        let input = json!({"virtualTime":true,"networkEnabled":true,"documentUrl":"https://example.test/page","nodes":[],"selectors":{},"scripts":[r#"
            const controller=new AbortController(), why={};
            fetch('/resource',{signal:controller.signal}).then(
                ()=>document.title="fulfilled",e=>document.title=e===why?"aborted":"wrong reason");
        "#]});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        let result = page.snapshot().unwrap();
        assert_eq!(result["fetches"][0]["url"], "https://example.test/resource");
        let id = &result["fetches"][0]["id"];
        page.execute(&json!({"scripts":["controller.abort(why)"]}))
            .unwrap();
        let result = page.snapshot().unwrap();
        assert_eq!(result["title"], "aborted");
        assert_eq!(result["activeFetches"], json!([]));
        page.execute(&json!({"fetchResult":{"id":id,"url":"https://example.test/resource","redirected":false,"status":200,"statusText":"OK","headers":[],"body":""}})).unwrap();
        assert_eq!(page.snapshot().unwrap()["title"], "aborted");
    }

    #[test]
    fn no_host_process_or_filesystem_functions() {
        let result=evaluate(json!({"selectors":{}, "nodes":[],
            "scripts":["document.title = [typeof require, typeof process, typeof fetch].join(',');fetch('file:///etc/hosts').catch(e=>document.title+=','+e.name)"]})).unwrap();
        assert_eq!(result["title"], "undefined,undefined,function,TypeError");
    }
}
