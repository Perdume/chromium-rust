// DOMWindowCSS and SerializeIdentifier. See upstream/NOTICES and LGPL-2.1.
use blink_media::sheets::Condition;
use boa_engine::{
    Context, JsNativeError, JsResult, JsString, JsSymbol, JsValue, NativeFunction, js_string,
    object::{FunctionObjectBuilder, ObjectInitializer},
    property::Attribute,
};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::HashMap,
    io::{self, Write},
};

#[derive(Default)]
pub(crate) struct Queries {
    host: bool,
    cache: RefCell<HashMap<String, bool>>,
}
impl Queries {
    // One cache per document. Ask the browser process to use the same CSS
    // parser and feature preferences it uses for external sheets.
    fn query(&self, kind: Condition, text: &str, property: Option<&str>) -> bool {
        if !self.host || text.len() > 65536 || property.is_some_and(|s| s.len() > 65536) {
            return false;
        }
        let message =
            json!({"cssSupports":{"kind":kind,"text":text,"property":property}}).to_string();
        if let Some(value) = self.cache.borrow().get(&message) {
            return *value;
        }
        let mut reply = String::new();
        let mut out = io::stdout().lock();
        if writeln!(out, "{message}")
            .and_then(|_| out.flush())
            .is_err()
        {
            return false;
        }
        drop(out);
        if io::stdin().read_line(&mut reply).is_err() {
            return false;
        }
        let result = reply.trim() == "true";
        if message.len() <= 2048 && self.cache.borrow().len() < 512 {
            self.cache.borrow_mut().insert(message, result);
        }
        result
    }
    pub(crate) fn matches(&self, kind: Condition, text: &str) -> bool {
        self.query(kind, text, None)
    }
}

fn argument(args: &[JsValue], cx: &mut Context) -> JsResult<JsString> {
    args.first()
        .ok_or_else(|| JsNativeError::typ().with_message("Missing CSS argument"))?
        .to_string(cx)
}
fn supports(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let first = argument(args, cx)?.to_std_string_lossy();
    let second = args
        .get(1)
        .map(|v| v.to_string(cx).map(|s| s.to_std_string_lossy()))
        .transpose()?;
    let queries = cx.get_data::<Queries>().unwrap();
    Ok(match second {
        Some(value) => queries.query(Condition::Window, &value, Some(&first)),
        None => queries.matches(Condition::Window, &first),
    }
    .into())
}

pub(crate) fn escape(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let input = argument(args, cx)?;
    let mut out = Vec::with_capacity(input.len());
    let mut hyphen = false;
    // Preserve all non-ASCII units including unpaired surrogates. Only
    // ASCII participates in either of the two prefix checks.
    for (i, c) in input.iter().enumerate() {
        let digit = (48..=57).contains(&c);
        if c == 0 {
            out.push(0xfffd)
        } else if c < 32 || c == 127 || digit && (i == 0 || i == 1 && hyphen) {
            out.extend(format!("\\{c:x} ").encode_utf16());
        } else {
            if c < 128
                && !digit
                && !(c as u8).is_ascii_alphabetic()
                && c != 95
                && (c != 45 || input.len() == 1)
            {
                out.push(92);
            }
            out.push(c)
        }
        hyphen = i == 0 && c == 45;
    }
    Ok(JsString::from(out.as_slice()).into())
}

pub(crate) fn install(cx: &mut Context, host: bool) -> JsResult<()> {
    cx.insert_data(Queries {
        host,
        ..Default::default()
    });
    let css = ObjectInitializer::new(cx)
        .property(
            JsSymbol::to_string_tag(),
            js_string!("CSS"),
            Attribute::CONFIGURABLE,
        )
        .build();
    crate::events::numeric::install(&css, cx)?;
    for (name, f) in [
        ("escape", NativeFunction::from_fn_ptr(escape)),
        ("supports", NativeFunction::from_fn_ptr(supports)),
    ] {
        let method = FunctionObjectBuilder::new(cx.realm(), f)
            .name(js_string!(name))
            .length(1)
            .build();
        css.create_data_property_or_throw(js_string!(name), method, cx)?;
    }
    cx.register_global_property(
        js_string!("CSS"),
        css,
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}

#[test]
#[ignore = "requires upstream/compare-escape.sh"]
fn blink_escape() {
    let expected = std::fs::read(std::env::var("BLINK_ESCAPE_VECTORS").unwrap()).unwrap();
    let mut cx = Context::default();
    let mut actual = vec![];
    let mut emit = |s: &[u16]| {
        let result = escape(&JsValue::undefined(), &[JsString::from(s).into()], &mut cx).unwrap();
        actual.extend(
            result
                .as_string()
                .unwrap()
                .iter()
                .flat_map(u16::to_le_bytes),
        );
    };
    emit(&(0..=65535).collect::<Vec<_>>());
    for unit in 0..128 {
        emit(&[unit]);
        emit(&[45, unit]);
    }
    emit(
        &(0xd800..0xdc00)
            .flat_map(|c| [c, c + 1024])
            .collect::<Vec<_>>(),
    );
    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.iter().zip(&expected).position(|(a, b)| a != b), None);
    println!("Blink matched {} serialized UTF-16 units", actual.len() / 2);
}
