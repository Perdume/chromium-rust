// Blink ScriptLoader::DidNotifySubtreeInsertionsToDocument, ChildrenChanged,
// PrepareScript and PendingScript::ExecuteScriptBlockInternal.
use super::*;
#[path = "../../../../src/blink/classic.rs"]
mod classic;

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

pub fn execute(doc: &JsObject, script: Option<&JsObject>, source: &str, cx: &mut Context) {
    let prev = update(doc, |n| {
        std::mem::replace(&mut n.current_script, script.cloned())
    });
    let result = cx.eval(boa_engine::Source::from_bytes(source));
    update(doc, |n| n.current_script = prev);
    if let Err(e) = result {
        crate::report_exception(e, cx);
    }
}

// PendingScript pushes a null currentScript for modules. The promise jobs
// run at the next checkpoint after any enclosing classic has returned.
pub fn module(source: &str, cx: &mut Context) {
    let parsed = boa_engine::Module::parse(boa_engine::Source::from_bytes(source), None, cx);
    let result = parsed.and_then(|m| {
        let done = m.load_link_evaluate(cx);
        let reject = NativeFunction::from_fn_ptr(|_, args, cx| {
            crate::report_exception(
                boa_engine::JsError::from_opaque(args.get_or_undefined(0).clone()),
                cx,
            );
            Ok(JsValue::undefined())
        })
        .to_js_function(cx.realm());
        done.catch(reject, cx)
    });
    if let Err(e) = result {
        crate::report_exception(e, cx);
    }
}

fn candidate(o: &JsObject) -> bool {
    get(o, |n| n.kind == 1 && n.name == "SCRIPT" && !n.started)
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
    if incoming.is_empty() {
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
        // The worker has no fetch capability. A src script must never
        // fall back to executing its text as an inline script.
        if attr(&o, "src").is_some() {
            continue;
        }
        if !classic {
            if field("type").is_some_and(|t| t.eq_ignore_ascii_case("module")) {
                module(&source.to_std_string_lossy(), cx);
            }
            continue;
        }
        if attr(&o, "nomodule").is_some()
            || !classic::supported_event(field("for").as_deref(), field("event").as_deref())
        {
            continue;
        }
        execute(&doc, Some(&o), &source.to_std_string_lossy(), cx);
    }
}
