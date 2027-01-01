mod media;
mod numbers;
mod timers;
mod uri;
// The worker has no filesystem, HTTP, process, or native module APIs exposed to scripts.
use boa_engine::{
    Context, JsResult, JsString, JsValue, NativeFunction, Source, js_string,
    object::{FunctionObjectBuilder, JsObject, ObjectInitializer, builtins::JsArray},
    property::{Attribute, PropertyDescriptor},
};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn lookup(this: &JsValue, args: &[JsValue], cx: &mut Context, by_id: bool) -> JsResult<JsValue> {
    let Some(doc) = this.as_object() else {
        return Ok(JsValue::null());
    };
    let Some(arg) = args.first() else {
        return Ok(JsValue::null());
    };
    let key = arg.to_string(cx)?.to_std_string_escaped();
    let selector = if by_id { format!("#{key}") } else { key };
    let map = doc.get(js_string!("_selectors"), cx)?.to_object(cx)?;
    let idx = map.get(JsString::from(selector), cx)?;
    let Some(n) = idx.as_number() else {
        return Ok(JsValue::null());
    };
    doc.get(js_string!("_nodes"), cx)?
        .to_object(cx)?
        .get(n as u32, cx)
}

// The worker currently mirrors a bounded, static list of elements.
fn by_tag(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let name = args
        .first()
        .ok_or_else(|| boa_engine::JsNativeError::typ().with_message("Missing tag name"))?
        .to_string(cx)?
        .to_std_string_escaped()
        .to_ascii_uppercase();
    let all = name == "*";
    let key = JsString::from(name);
    let nodes = JsArray::from_object(
        this.to_object(cx)?
            .get(js_string!("_nodes"), cx)?
            .to_object(cx)?,
    )?;
    let result = JsArray::new(cx)?;
    for i in 0..nodes.length(cx)?.min(2048) {
        if let Some(node) = nodes.get(i as u32, cx)?.as_object()
            && (all || node.get(js_string!("tagName"), cx)?.as_string().as_ref() == Some(&key))
        {
            result.push(node, cx)?;
        }
    }
    Ok(result.into())
}

fn add_listener(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if let [event, callback, ..] = args
        && event.as_string() == Some(js_string!("click"))
        && callback.is_callable()
    {
        let list = this
            .to_object(cx)?
            .get(js_string!("_click"), cx)?
            .to_object(cx)?;
        JsArray::from_object(list)?.push(callback.clone(), cx)?;
    }
    Ok(JsValue::undefined())
}

// Document::SetReadyState and FinishedParsing dispatch synchronously.
// Each collection is per document or per window, not shared across tabs.
const EVENTS: &[&str] = &[
    "DOMContentLoaded",
    "readystatechange",
    "load",
    "error",
    "resize",
    "visibilitychange",
    "webkitvisibilitychange",
];

fn on_lifecycle(
    this: &JsValue,
    args: &[JsValue],
    cx: &mut Context,
    remove: bool,
) -> JsResult<JsValue> {
    let [event, f, ..] = args else {
        return Ok(JsValue::undefined());
    };
    let name = event.to_string(cx)?.to_std_string_escaped();
    if f.is_callable() && EVENTS.contains(&name.as_str()) {
        let target = this.as_object().unwrap_or_else(|| cx.global_object());
        let key = JsString::from(format!("_events_{name}"));
        if let Some(list) = target.get(key, cx)?.as_object() {
            let list = JsArray::from_object(list)?;
            match (remove, list.index_of(f.clone(), None, cx)?) {
                (false, None) => {
                    list.push(f.clone(), cx)?;
                }
                (true, Some(idx)) => {
                    list.set(idx, JsValue::undefined(), true, cx)?;
                }
                _ => {}
            }
        }
    }
    Ok(JsValue::undefined())
}

fn dispatch(target: &JsObject, receiver: &JsObject, name: &str, cx: &mut Context) -> JsResult<()> {
    dispatch_event(target, receiver, name, None, cx)
}

fn report_exception(error: boa_engine::JsError, cx: &mut Context) {
    eprintln!("script: {error}");
    let window = cx.global_object();
    if let Ok(value) = error.into_opaque(cx)
        && let Err(e) = dispatch_event(&window, &window, "error", Some(value), cx)
    {
        eprintln!("error event: {e}");
    }
}

fn dispatch_event(
    target: &JsObject,
    receiver: &JsObject,
    name: &str,
    error: Option<JsValue>,
    cx: &mut Context,
) -> JsResult<()> {
    let events = receiver
        .get(JsString::from(format!("_events_{name}")), cx)?
        .to_object(cx)?;
    let events = JsArray::from_object(events)?;
    let count = events.length(cx)?.min(1024);
    let event = ObjectInitializer::new(cx)
        .property(js_string!("target"), target.clone(), Attribute::empty())
        .property(
            js_string!("currentTarget"),
            receiver.clone(),
            Attribute::empty(),
        )
        .property(js_string!("type"), JsString::from(name), Attribute::empty())
        .build();
    let mut handler_args = None;
    if let Some(error) = error {
        let message = error
            .to_string(cx)
            .unwrap_or(js_string!("Uncaught exception"));
        event.create_data_property_or_throw(js_string!("error"), error.clone(), cx)?;
        event.create_data_property_or_throw(js_string!("message"), message.clone(), cx)?;
        handler_args = Some([
            message.into(),
            js_string!("").into(),
            0.into(),
            0.into(),
            error,
        ]);
    }
    let args = [JsValue::from(event)];
    let this = JsValue::from(receiver.clone());
    let handler = receiver.get(JsString::from(format!("on{name}")), cx)?;
    for i in 0..=count {
        let value = if i == count {
            handler.clone()
        } else {
            events.get(i as u32, cx)?
        };
        let params: &[JsValue] = if i == count
            && let Some(values) = &handler_args
        {
            values
        } else {
            &args
        };
        if let Some(f) = value.as_callable()
            && let Err(e) = f.call(&this, params, cx)
        {
            eprintln!("event: {e}");
        }
    }
    Ok(())
}

// Keep lexical bindings, element identity and callbacks alive for this document only.
struct Realm {
    cx: Context,
    doc: JsObject,
    nodes: Vec<JsObject>,
}

impl Realm {
    fn new(data: &Value) -> JsResult<Self> {
        let mut cx = timers::context(data["virtualTime"] == true)?;
        media::install(&mut cx)?;
        uri::install(&mut cx)?;
        numbers::install(&mut cx)?;
        cx.runtime_limits_mut().set_loop_iteration_limit(150_000);
        cx.runtime_limits_mut().set_recursion_limit(96);
        let nodes = JsValue::from_json(&data["nodes"], &mut cx)?;
        let array = nodes.to_object(&mut cx)?;
        let add = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(add_listener))
            .name(js_string!("addEventListener"))
            .length(2)
            .build();
        let mut elements = Vec::new();
        for i in 0..data["nodes"].as_array().map_or(0, Vec::len) {
            let el = array.get(i as u32, &mut cx)?.to_object(&mut cx)?;
            el.define_property_or_throw(
                js_string!("addEventListener"),
                PropertyDescriptor::builder().value(add.clone()),
                &mut cx,
            )?;
            el.define_property_or_throw(
                js_string!("_click"),
                PropertyDescriptor::builder().value(JsArray::new(&mut cx)?),
                &mut cx,
            )?;
            elements.push(el);
        }
        let selectors = JsValue::from_json(&data["selectors"], &mut cx)?;
        let title = JsString::from(data["title"].as_str().unwrap_or_default());
        let timeline = timers::frames::timeline(&mut cx);
        let visible = data["visible"] != false;
        timers::frames::set_visible(&mut cx, visible);
        let doc = ObjectInitializer::new(&mut cx)
            .property(js_string!("timeline"), timeline, Attribute::ENUMERABLE)
            .function(
                NativeFunction::from_fn_ptr(by_tag),
                js_string!("getElementsByTagName"),
                1,
            )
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
            .property(js_string!("_nodes"), nodes.clone(), Attribute::empty())
            .property(js_string!("_selectors"), selectors, Attribute::empty())
            .function(
                NativeFunction::from_fn_ptr(|t, a, c| lookup(t, a, c, true)),
                js_string!("getElementById"),
                1,
            )
            .function(
                NativeFunction::from_fn_ptr(|t, a, c| lookup(t, a, c, false)),
                js_string!("querySelector"),
                1,
            )
            .build();
        for receiver in [&doc, &cx.global_object()] {
            for (name, callback) in [
                (
                    js_string!("addEventListener"),
                    NativeFunction::from_fn_ptr(|t, a, c| on_lifecycle(t, a, c, false)),
                ),
                (
                    js_string!("removeEventListener"),
                    NativeFunction::from_fn_ptr(|t, a, c| on_lifecycle(t, a, c, true)),
                ),
            ] {
                let add = FunctionObjectBuilder::new(cx.realm(), callback)
                    .name(name.clone())
                    .length(2)
                    .build();
                receiver.define_property_or_throw(
                    name,
                    PropertyDescriptor::builder()
                        .value(add)
                        .configurable(true)
                        .writable(true),
                    &mut cx,
                )?;
            }
            for name in EVENTS {
                receiver.define_property_or_throw(
                    JsString::from(format!("_events_{name}")),
                    PropertyDescriptor::builder().value(JsArray::new(&mut cx)?),
                    &mut cx,
                )?;
            }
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
            nodes: elements,
        })
    }
    fn execute(&mut self, data: &Value) -> JsResult<()> {
        // Refresh the host's viewport and current image candidates before
        // dispatching callbacks so a zoom/resize preserves element identity.
        let cx = &mut self.cx;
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
            let window = cx.global_object();
            for name in ["visibilitychange", "webkitvisibilitychange"] {
                dispatch(&self.doc, &self.doc, name, cx)?;
                dispatch(&self.doc, &window, name, cx)?;
            }
            cx.run_jobs()?;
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
                && let Some(node) = self.nodes.get(index as usize)
                && let Some(src) = pair[1].as_str()
            {
                node.set(js_string!("currentSrc"), JsString::from(src), false, cx)?;
                node.set(
                    js_string!("src"),
                    JsString::from(pair[2].as_str().unwrap_or_default()),
                    false,
                    cx,
                )?;
                node.set(
                    js_string!("naturalWidth"),
                    pair[3].as_f64().unwrap_or_default(),
                    false,
                    cx,
                )?;
                node.set(
                    js_string!("naturalHeight"),
                    pair[4].as_f64().unwrap_or_default(),
                    false,
                    cx,
                )?;
            }
        }
        for item in data["scripts"].as_array().into_iter().flatten() {
            if let Some(phase) = item["phase"].as_str() {
                let cx = &mut self.cx;
                let window = cx.global_object();
                match phase {
                    "DOMContentLoaded" => {
                        dispatch(&self.doc, &self.doc, phase, cx)?;
                        dispatch(&self.doc, &window, phase, cx)?;
                    }
                    "interactive" | "complete" => {
                        self.doc.define_property_or_throw(
                            js_string!("readyState"),
                            PropertyDescriptor::builder()
                                .value(JsString::from(phase))
                                .configurable(true),
                            cx,
                        )?;
                        dispatch(&self.doc, &self.doc, "readystatechange", cx)?;
                        if phase == "complete" {
                            cx.run_jobs()?;
                            dispatch(&self.doc, &window, "load", cx)?;
                        }
                    }
                    _ => {}
                }
            } else if let Some(source) = item.as_str()
                && let Err(e) = self.cx.eval(Source::from_bytes(source))
            {
                report_exception(e, &mut self.cx);
            }
            self.cx.run_jobs()?;
        }
        Ok(())
    }
    fn click(&mut self, i: usize, inline: &str) -> JsResult<()> {
        let Some(node) = self.nodes.get(i) else {
            return Ok(());
        };
        let cx = &mut self.cx;
        let event = ObjectInitializer::new(cx)
            .property(js_string!("target"), node.clone(), Attribute::empty())
            .property(
                js_string!("currentTarget"),
                node.clone(),
                Attribute::empty(),
            )
            .property(js_string!("type"), js_string!("click"), Attribute::empty())
            .build();
        let args = [JsValue::from(event)];
        let target = JsValue::from(node.clone());
        let callbacks = JsArray::from_object(node.get(js_string!("_click"), cx)?.to_object(cx)?)?;
        let count = callbacks.length(cx)?.min(1024);
        let handler = if inline.is_empty() {
            node.get(js_string!("onclick"), cx)?
        } else {
            let source = format!("(function(event){{{inline}\n}})");
            cx.eval(Source::from_bytes(&source))?
        };
        if let Some(f) = handler.as_callable() {
            f.call(&target, &args, cx)?;
        }
        for index in 0..count {
            if let Some(f) = callbacks.get(index as u32, cx)?.as_callable() {
                f.call(&target, &args, cx)?;
            }
        }
        Ok(())
    }
    fn snapshot(&mut self) -> JsResult<Value> {
        let cx = &mut self.cx;
        cx.run_jobs()?;
        let title = self
            .doc
            .get(js_string!("title"), cx)?
            .to_string(cx)?
            .to_std_string_escaped();
        let mut nodes = Vec::new();
        let mut clicks = Vec::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            if JsArray::from_object(node.get(js_string!("_click"), cx)?.to_object(cx)?)?
                .length(cx)?
                > 0
                || node.get(js_string!("onclick"), cx)?.is_callable()
            {
                clicks.push(idx);
            }
            let mut item = json!({});
            for key in ["textContent", "innerText", "style"] {
                let v = node.get(JsString::from(key), cx)?;
                item[key] = v.to_json(cx)?.unwrap_or(Value::Null);
            }
            nodes.push(item);
        }
        Ok(json!({"title":title,"nodes":nodes,"clicks":clicks,"nextWakeUs":timers::next_delay(cx)}))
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
    use io::Write;
    let mut realm: Option<Realm> = None;
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let data: Value = serde_json::from_str(&line?)?;
        if realm.is_none() {
            realm = Some(Realm::new(&data).map_err(|e| e.to_string())?);
        }
        let page = realm.as_mut().unwrap();
        page.execute(&data).map_err(|e| e.to_string())?;
        if let Some(index) = data["click"].as_u64()
            && let Err(e) = page.click(index as usize, data["inline"].as_str().unwrap_or(""))
        {
            eprintln!("click: {e}");
        }
        if let Some(budget) = data["pumpMs"].as_u64() {
            timers::pump(&mut page.cx, budget.try_into()?).map_err(|e| e.to_string())?;
        }
        let output = page.snapshot().map_err(|e| e.to_string())?;
        let serialized = serde_json::to_vec(&output)?;
        if serialized.len() > 8_000_000 {
            return Err("output too large".into());
        }
        stdout.write_all(&serialized)?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_and_updates_an_element() {
        let result=evaluate(json!({
            "selectors":{"#answer":0}, "nodes":[{"textContent":"hello","style":{}}],
            "scripts":["document.title = document.getElementById('answer').textContent.toUpperCase()",
                       "document.querySelector('#answer').textContent = String(6 * 7)"]
        })).unwrap();
        assert_eq!(result["title"], "HELLO");
        assert_eq!(result["nodes"][0]["textContent"], "42");
    }
    #[test]
    fn click_preserves_bindings_and_element_identity() {
        let input = json!({"selectors":{"#btn":0}, "nodes":[{"textContent":"0","style":{}}],
            "scripts":["let n = 11; const btn = document.querySelector('#btn'); btn.addEventListener('click', e => { if (e.target === btn) btn.textContent = String(++n) })"]});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        assert_eq!(page.snapshot().unwrap()["clicks"], json!([0]));
        page.click(0, "").unwrap();
        assert_eq!(page.snapshot().unwrap()["nodes"][0]["textContent"], "12");
        page.click(0, "document.title = this.textContent").unwrap();
        let result = page.snapshot().unwrap();
        assert_eq!(result["title"], "12");
        assert_eq!(result["nodes"][0]["textContent"], "13");
    }
    #[test]
    fn click_can_restart_timer_after_an_initial_run() {
        let input = json!({"virtualTime":true, "nodes":[{"id":"btn","textContent":"0","style":{}}],
            "selectors":{"#btn":0},
            "scripts":["let n = 0; const btn = document.getElementById('btn'); btn.onclick = () => setTimeout(() => btn.textContent = String(++n), 10)"]});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        for i in 1..=2 {
            page.click(0, "").unwrap();
            let snapshot = page.snapshot().unwrap();
            assert_eq!(snapshot["nextWakeUs"], 10_000);
            assert_eq!(snapshot["nodes"][0]["textContent"], (i - 1).to_string());
            timers::pump(&mut page.cx, i * 10).unwrap();
            assert_eq!(
                page.snapshot().unwrap()["nodes"][0]["textContent"],
                i.to_string()
            );
        }
    }
    #[test]
    fn no_host_process_or_filesystem_functions() {
        let result=evaluate(json!({"selectors":{}, "nodes":[],
            "scripts":["document.title = [typeof require, typeof process, typeof fetch].join(',')"]})).unwrap();
        assert_eq!(result["title"], "undefined,undefined,undefined");
    }
}
