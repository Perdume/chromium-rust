// Blink ScriptLoader::DidNotifySubtreeInsertionsToDocument, ChildrenChanged,
// PrepareScript and PendingScript::ExecuteScriptBlockInternal.
use super::*;
use crate::modules::ScriptType;
#[path = "../../../../src/blink/base.rs"]
mod base;
#[path = "../../../../src/blink/classic.rs"]
mod classic;

// Script may change <base> and insert an import map in one JS turn,
// before the browser receives the next DOM snapshot.
pub(super) fn base_uri(doc: &JsObject, cx: &Context) -> String {
    let document = crate::modules::document_url(cx);
    let Ok(url) = url::Url::parse(&document) else {
        return document;
    };
    descendants(doc)
        .filter(|node| get(node, |n| n.name == "BASE" && n.kind == 1))
        .find_map(|node| attr(&node, "href"))
        .and_then(|href| base::resolve(&url, &href.to_std_string_lossy()))
        .map(String::from)
        .unwrap_or(document)
}

pub(super) fn text(o: &JsObject) -> JsString {
    let mut units = Vec::new();
    for t in children(o) {
        get(&t, |n| {
            if n.kind == 3 {
                units.extend(n.text.iter())
            }
        });
    }
    JsString::from(units.as_slice())
}

pub fn execute(
    doc: &JsObject,
    script: Option<&JsObject>,
    source: &str,
    url: &str,
    line: u32,
    cx: &mut Context,
) {
    run(doc, script, source, url, line, None, cx)
}

pub fn external(
    doc: &JsObject,
    script: Option<&JsObject>,
    source: &str,
    url: &str,
    origin: crate::modules::ClassicOrigin,
    cx: &mut Context,
) {
    // ClassicScript::CreateFromResource reports the original URL without
    // a fragment. The import base lives on the script record separately.
    let file = url.split('#').next().unwrap_or_default();
    run(doc, script, source, file, 1, Some(origin), cx)
}

fn run(
    doc: &JsObject,
    script: Option<&JsObject>,
    source: &str,
    url: &str,
    line: u32,
    origin: Option<crate::modules::ClassicOrigin>,
    cx: &mut Context,
) {
    let prev = update(doc, |n| {
        std::mem::replace(&mut n.current_script, script.cloned())
    });
    let src = boa_engine::Source::from_bytes(source).with_path(std::path::Path::new(url));
    let muted = origin.as_ref().is_some_and(|o| o.muted);
    let mut metadata: boa_engine::HostDefined = Default::default();
    metadata.insert(boa_engine::script::ScriptOrigin {
        line_offset: line.saturating_sub(1),
        muted,
    });
    if let Some(origin) = origin {
        metadata.insert(origin);
    }
    let result = boa_engine::Script::parse_with_host_defined(src, None, metadata, cx)
        .and_then(|s| s.evaluate(cx));
    update(doc, |n| n.current_script = prev);
    if let Err(e) = result {
        if muted && e.source_position().is_none() {
            crate::events::report_muted(cx);
        } else {
            crate::events::report_at(e, url, crate::events::source_line(source, line), cx);
        }
    }
}

fn candidate(o: &JsObject) -> bool {
    get(o, |n| {
        n.kind == 1 && n.html() && n.name == "SCRIPT" && !n.started
    })
}

fn script_kind(o: &JsObject) -> (bool, bool) {
    let typ = attr(o, "type").map(|v| v.to_std_string_lossy());
    let language = attr(o, "language").map(|v| v.to_std_string_lossy());
    let classic = classic::classic(typ.as_deref(), language.as_deref());
    let recognized = classic
        || typ.is_some_and(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "module" | "importmap" | "speculationrules" | "webbundle"
            )
        });
    (classic, recognized)
}

// Empty, disconnected and invalid-type scripts return from PrepareScript
// before the already-started flag is set. A later insertion can run them.
pub(super) fn parsed(o: &JsObject) {
    if get(o, |n| n.name == "SCRIPT")
        && ((attr(o, "src").is_none() && text(o).is_empty())
            || kind(&root(o)) != 9
            || !script_kind(o).1)
    {
        update(o, |n| n.started = false);
    }
}

pub(super) fn inserted(p: &JsObject, incoming: &[JsObject], cx: &mut Context) {
    if incoming.is_empty() && !candidate(p) {
        return;
    }
    let doc = root(p);
    if kind(&doc) != 9 || doc.downcast_ref::<Target>().unwrap().parent.is_none() {
        return;
    }
    let mut scripts = Vec::new();
    if candidate(p) {
        scripts.push(p.clone());
    }
    for child in incoming {
        scripts.extend(
            std::iter::once(child.clone())
                .chain(descendants(child))
                .filter(candidate),
        );
    }
    for o in scripts {
        if !candidate(&o) || root(&o) != doc {
            continue;
        }
        let field = |key| attr(&o, key).map(|s| s.to_std_string_lossy());
        let source = text(&o);
        if source.is_empty() && attr(&o, "src").is_none() {
            continue;
        }
        let (classic, recognized) = script_kind(&o);
        if !recognized {
            continue;
        }
        update(&o, |n| n.started = true);
        let base = base_uri(&doc, cx);
        if field("type").is_some_and(|t| t.eq_ignore_ascii_case("importmap")) {
            if field("src").is_some() {
                crate::modules::enqueue(
                    &doc,
                    &o,
                    ScriptType::ImportMapError,
                    String::new(),
                    None,
                    cx,
                );
            } else {
                crate::modules::register_map(&source.to_std_string_lossy(), &base, cx);
            }
            continue;
        }
        let module = field("type").is_some_and(|t| t.eq_ignore_ascii_case("module"));
        if !module
            && (!classic
                || attr(&o, "nomodule").is_some()
                || !classic::supported_event(field("for").as_deref(), field("event").as_deref()))
        {
            continue;
        }
        let mut options =
            crate::modules::Options::new(field("crossorigin").as_deref(), field("referrerpolicy"));
        if let Some(src) = field("src") {
            if src.trim_ascii().is_empty() {
                let target = o.clone();
                crate::timers::queue_dom_task(cx, move |cx| {
                    crate::events::emit(&target, &target, "error", cx)?;
                    Ok(JsValue::undefined())
                });
                continue;
            }
            let url = url::Url::parse(&base).and_then(|b| b.join(&src)).ok();
            crate::modules::enqueue(
                &doc,
                &o,
                if module {
                    ScriptType::Module(field("integrity"), options)
                } else {
                    options.charset = field("charset");
                    ScriptType::Classic(field("integrity"), options)
                },
                url.map(String::from).unwrap_or_default(),
                None,
                cx,
            );
        } else if module {
            let prepared =
                crate::modules::prepare_inline(&source.to_std_string_lossy(), &base, 0, cx);
            crate::modules::enqueue(
                &doc,
                &o,
                ScriptType::Module(None, options),
                base,
                Some(prepared),
                cx,
            );
        } else {
            execute(&doc, Some(&o), &source.to_std_string_lossy(), &base, 0, cx);
        }
    }
}
