// Blink core/fetch/headers.cc, fetch_header_list.cc and platform/network/http_parsers.cc.
use super::*;
use crate::pair_iterable::PairIterable;
use boa_engine::{
    JsArgs, JsData, JsString, JsSymbol, NativeFunction,
    class::{Class, ClassBuilder},
    object::builtins::JsArray,
    property::Attribute,
};
use boa_gc::{Finalize, Trace};
use std::ops::Range;

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid HTTP header")
}

pub(super) fn token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
fn field_name(mut name: String) -> JsResult<String> {
    if !token(&name) {
        return Err(invalid().into());
    }
    name.make_ascii_lowercase();
    Ok(name)
}

fn normalize(value: &str) -> JsResult<&str> {
    let value = value.trim_matches([' ', '\t', '\r', '\n']);
    if value.contains(['\0', '\r', '\n']) {
        return Err(invalid().into());
    }
    Ok(value)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Guard {
    #[default]
    None,
    Request,
    NoCors,
    Response,
    Immutable,
}

// Keep the sorted Fetch iteration view up to date. A Set-Cookie field
// occupies its own slot even when get() combines all its values.
#[derive(Clone, Default, JsData, Trace, Finalize)]
pub(super) struct Headers {
    #[unsafe_ignore_trace]
    guard: Guard,
    fields: Vec<(String, String)>,
}

impl Headers {
    fn permits(&self, name: &str, value: &str, action: &str) -> JsResult<bool> {
        match self.guard {
            Guard::Immutable => Err(JsNativeError::typ()
                .with_message("Headers are immutable")
                .into()),
            Guard::Request => Ok(policy::request_header(name, value)),
            Guard::NoCors => {
                if action == "delete" {
                    return Ok(matches!(
                        name,
                        "accept"
                            | "accept-language"
                            | "content-language"
                            | "content-type"
                            | "range"
                    ));
                }
                if action == "append"
                    && let Some((_, prior)) = self.fields[self.range(name)].first()
                {
                    // Check the combined length including the comma and space.
                    if value.len() > 256 {
                        return Ok(false);
                    }
                    return Ok(policy::no_cors(name, &format!("{prior}, {value}")));
                }
                Ok(policy::no_cors(name, value))
            }
            Guard::Response => Ok(!matches!(name, "set-cookie" | "set-cookie2")),
            Guard::None => Ok(true),
        }
    }
    pub(super) fn fill(guard: Guard, fields: Vec<(String, String)>) -> JsResult<Self> {
        let mut h = Self {
            guard,
            fields: vec![],
        };
        for (key, value) in fields {
            let name = field_name(key)?;
            let value = normalize(&value)?;
            if h.permits(&name, value, "append")? {
                h.append(name, value);
            }
        }
        Ok(h)
    }
    pub(super) fn response(fields: Vec<(String, String)>, mime: &str) -> JsResult<Self> {
        let mut h = Self::fill(Guard::Response, fields)?;
        h.set_mime(mime)?;
        Ok(h)
    }
    pub(super) fn set_mime(&mut self, mime: &str) -> JsResult<()> {
        if !mime.is_empty()
            && self.range("content-type").is_empty()
            && self.permits("content-type", mime, "append")?
        {
            self.append("content-type".into(), mime);
        }
        Ok(())
    }
    pub(super) fn snapshot(&self) -> Vec<(String, String)> {
        self.fields.clone()
    }
    pub(super) fn received(fields: Vec<(String, String)>) -> JsResult<Self> {
        let mut result = Self::fill(Guard::Response, fields)?;
        result.guard = Guard::Immutable;
        Ok(result)
    }
    pub(super) fn immutable(location: Option<String>) -> Self {
        let mut h = Self {
            guard: Guard::Immutable,
            fields: vec![],
        };
        if let Some(url) = location {
            h.append("location".into(), &url);
        }
        h
    }
    pub(super) fn content_type(&self) -> String {
        self.fields[self.range("content-type")]
            .first()
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }
    fn range(&self, name: &str) -> Range<usize> {
        let lo = self.fields.partition_point(|(key, _)| key.as_str() < name);
        let hi = self.fields.partition_point(|(key, _)| key.as_str() <= name);
        lo..hi
    }

    fn append(&mut self, name: String, value: &str) {
        let range = self.range(&name);
        if name != "set-cookie" && !range.is_empty() {
            let previous = &mut self.fields[range.start].1;
            previous.push_str(", ");
            previous.push_str(value);
        } else {
            self.fields.insert(range.end, (name, value.to_owned()));
        }
    }

    fn call(action: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let obj = this
            .as_object()
            .filter(|o| o.is::<Self>())
            .ok_or_else(invalid)?;
        if matches!(action, "forEach" | "keys" | "values" | "entries") {
            return Self::iterate(action, obj, this, args, cx);
        }
        if action == "getSetCookie" {
            let list = obj.downcast_ref::<Self>().unwrap();
            let cookies = list.fields[list.range("set-cookie")]
                .iter()
                .map(|(_, v)| JsString::from(v.as_str()).into());
            return Ok(JsArray::from_iter(cookies, cx).into());
        }
        // Web IDL runs user conversions before checking the HTTP syntax.
        let write = matches!(action, "append" | "set");
        if args.len() < if write { 2 } else { 1 } {
            return Err(invalid().into());
        }
        let name = byte_string(&args[0], cx)?;
        let value = if write {
            byte_string(&args[1], cx)?
        } else {
            String::new()
        };
        let name = field_name(name)?;
        let value = normalize(&value)?;
        let mut list = obj.downcast_mut::<Self>().unwrap();
        if (write || action == "delete") && !list.permits(&name, value, action)? {
            return Ok(JsValue::undefined());
        }
        let range = list.range(&name);
        match action {
            "has" => return Ok((!range.is_empty()).into()),
            "get" => {
                if range.is_empty() {
                    return Ok(JsValue::null());
                }
                let values = list.fields[range]
                    .iter()
                    .map(|(_, v)| v.as_str())
                    .collect::<Vec<_>>();
                return Ok(JsString::from(values.join(", ")).into());
            }
            "delete" => {
                list.fields.drain(range);
            }
            "set" => {
                list.fields.splice(range, [(name, value.to_owned())]);
            }
            "append" => list.append(name, value),
            _ => unreachable!(),
        }
        Ok(JsValue::undefined())
    }
}

impl PairIterable for Headers {
    fn at(&self, index: usize) -> Option<(JsValue, JsValue)> {
        self.fields.get(index).map(|(k, v)| {
            (
                JsString::from(k.as_str()).into(),
                JsString::from(v.as_str()).into(),
            )
        })
    }
}

impl Class for Headers {
    const NAME: &'static str = "Headers";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);

    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let mut headers = Self::default();
        let init = args.get_or_undefined(0);
        if !init.is_undefined() {
            for (name, value) in crate::sequence::string_pairs(init, cx, byte_string)? {
                headers.append(field_name(name)?, normalize(&value)?);
            }
        }
        Ok(headers)
    }

    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (method, len) in [
            ("get", 1),
            ("has", 1),
            ("set", 2),
            ("append", 2),
            ("delete", 1),
            ("getSetCookie", 0),
            ("forEach", 1),
            ("keys", 0),
            ("values", 0),
            ("entries", 0),
        ] {
            class.method(
                JsString::from(method),
                len,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    Self::call(method, this, args, cx)
                }),
            );
        }
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}

#[test]
#[ignore = "run via upstream/compare-headers.sh"]
fn blink_header_bytes() {
    let path = std::env::var("BLINK_HEADERS_VECTORS").unwrap();
    let mut expected = std::fs::read(path).unwrap().into_iter();
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            let input = String::from_iter([char::from(a), char::from(b)]);
            let valid = expected.next().unwrap() != 0;
            assert_eq!(field_name(input.clone()).is_ok(), valid, "name {input:?}");
            let length = expected.next().unwrap();
            let reference = (length != 255).then(|| {
                (0..length)
                    .map(|_| char::from(expected.next().unwrap()))
                    .collect::<String>()
            });
            assert_eq!(
                normalize(&input).ok(),
                reference.as_deref(),
                "value {input:?}"
            );
        }
    }
    assert_eq!(expected.next(), None);
    println!("Blink matched 65536 two-byte header names and normalized values");
}
