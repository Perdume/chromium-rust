// Blink V8Initializer::MessageHandlerInMainThread, ErrorEvent and
// ExecutionContext::DispatchErrorEventInternal. See upstream/NOTICES.
use super::*;
use boa_engine::vm::SourcePath;

#[derive(Default)]
struct Location {
    file: String,
    line: u32,
    column: u32,
    muted: bool,
}

impl Location {
    fn resolve(path: SourcePath, position: Option<boa_ast::Position>) -> Option<Self> {
        let (path, offset, muted) = match path {
            SourcePath::Script {
                path,
                line_offset,
                muted,
            } => (path, line_offset, muted),
            SourcePath::Path(path) => (path, 0, false),
            _ => return None,
        };
        let (line, column) = position.map_or((0, 0), |p| {
            (offset.saturating_add(p.line_number()), p.column_number())
        });
        Some(Self {
            file: path.to_string_lossy().into_owned(),
            line,
            column,
            muted,
        })
    }
}

pub fn report(error: JsError, cx: &mut Context) {
    report_at(error, "", 0, cx)
}

pub fn report_at(error: JsError, file: &str, line: u32, cx: &mut Context) {
    // Use the first JS frame at the throw, not the code that dispatched
    // an event or installed a timer. Parse failures have no bytecode.
    let location = error
        .source_position()
        .and_then(|(path, pos)| {
            if matches!(path, SourcePath::Path(_)) && !file.is_empty() {
                return None;
            }
            Location::resolve(path, pos)
        })
        .unwrap_or_else(|| Location {
            file: file.into(),
            line,
            ..Location::default()
        });
    deliver(Some(error), location, cx)
}

pub fn report_muted(cx: &mut Context) {
    deliver(None, Location::default(), cx)
}

pub(super) fn report_value(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let error = JsError::from_opaque(required(args, 0)?.clone());
    let location = error
        .source_position()
        .and_then(|(path, pos)| Location::resolve(path, pos))
        .or_else(|| {
            cx.stack_trace().next().and_then(|frame| {
                let info = frame.position();
                Location::resolve(info.path, info.position)
            })
        })
        .unwrap_or_default();
    deliver(Some(error), location, cx);
    Ok(JsValue::undefined())
}

// Like V8's no-side-effects string conversion, avoid running getters,
// prototype traps, or a user-supplied toString while reporting an error.
fn diagnostic(e: &JsError) -> JsString {
    if let Some(native) = e.as_native() {
        return JsString::from(format!("Uncaught {}: {}", native.kind(), native.message()));
    }
    let Some(value) = e.as_opaque() else {
        return js_string!("Uncaught exception");
    };
    let Some(object) = value.as_object() else {
        return if let Some(s) = value.as_string() {
            JsString::concat(js_string!("Uncaught ").as_str(), s.as_str())
        } else {
            JsString::from(format!("Uncaught {}", value.display()))
        };
    };
    if !object.is::<boa_engine::builtins::error::Error>() {
        return js_string!("Uncaught exception");
    }
    let data = |object: &JsObject, key: JsString| {
        object
            .borrow()
            .properties()
            .get(&key.into())?
            .value()?
            .as_string()
    };
    let name = data(&object, js_string!("name"))
        .or_else(|| data(&object.prototype()?, js_string!("name")))
        .unwrap_or(js_string!("Error"));
    let message = data(&object, js_string!("message")).unwrap_or_default();
    if message.is_empty() {
        js_string!(&js_string!("Uncaught "), &name)
    } else {
        js_string!(&js_string!("Uncaught "), &name, &js_string!(": "), &message)
    }
}

fn deliver(error: Option<JsError>, location: Location, cx: &mut Context) {
    let Some(state) = cx.host_defined_mut().get_mut::<State>() else {
        return;
    };
    if state.reporting {
        return;
    }
    state.reporting = true;
    let result = (|| -> JsResult<()> {
        let visible = error.is_some() && !location.muted;
        let args = if let Some(e) = error.filter(|_| !location.muted) {
            let message = diagnostic(&e);
            vec![
                message.into(),
                JsString::from(location.file).into(),
                location.line.into(),
                location.column.into(),
                e.into_opaque(cx)?,
            ]
        } else {
            vec![
                js_string!("Script error.").into(),
                js_string!().into(),
                0.into(),
                0.into(),
                JsValue::null(),
            ]
        };
        let window = cx.global_object();
        let message = args[0].as_string().unwrap();
        let object = payload::error(args, cx)?;
        if dispatch(&window, &window, &object, true, cx)? && visible {
            eprintln!("script: {}", message.to_std_string_lossy());
        }
        Ok(())
    })();
    cx.host_defined_mut().get_mut::<State>().unwrap().reporting = false;
    if let Err(e) = result {
        eprintln!("error event: {e}");
    }
}
