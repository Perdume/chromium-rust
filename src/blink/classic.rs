// third_party/blink/common/mime_util/mime_util.cc
const JS_MIME: &[&str] = &[
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];
pub fn javascript(mime: &str) -> bool {
    JS_MIME.iter().any(|v| mime.eq_ignore_ascii_case(v))
}

pub fn classic(typ: Option<&str>, language: Option<&str>) -> bool {
    match typ {
        None => language.is_none_or(|s| s.is_empty() || javascript(&format!("text/{s}"))),
        Some("") => true,
        Some(value) => javascript(value.trim_ascii()),
    }
}

pub fn supported_event(target: Option<&str>, event: Option<&str>) -> bool {
    let (Some(target), Some(event)) = (target, event) else {
        return true;
    };
    target.trim_ascii().eq_ignore_ascii_case("window")
        && ["onload", "onload()"]
            .iter()
            .any(|name| event.trim_ascii().eq_ignore_ascii_case(name))
}
