// Blink core/fetch/response.cc and response_init.idl
use super::{headers::Headers, *};
use crate::blob::streams::body;
use boa_engine::{
    JsArgs, JsData, JsString, JsSymbol, NativeFunction,
    class::{Class, ClassBuilder},
    object::FunctionObjectBuilder,
    property::Attribute,
};
use boa_gc::{Finalize, Trace};

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid Response argument or receiver")
}
fn status_error() -> JsNativeError {
    JsNativeError::range().with_message("Invalid Response status")
}

struct Init {
    fields: Vec<(String, String)>,
    status: u16,
    text: String,
}

fn valid_reason(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c,'\t'|' '..='~'|'\u{80}'..='\u{ff}'))
}
fn null_status(status: u16) -> bool {
    matches!(status, 101 | 204 | 205 | 304)
}

impl Init {
    fn parse(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        let mut result = Self {
            fields: vec![],
            status: 200,
            text: String::new(),
        };
        if !value.is_null_or_undefined() {
            let dict = value.as_object().ok_or_else(invalid)?;
            // Web IDL processes dictionary members alphabetically.
            let h = dict.get(js_string!("headers"), cx)?;
            if !h.is_undefined() {
                result.fields = crate::sequence::string_pairs(&h, cx, byte_string)?;
            }
            let status = dict.get(js_string!("status"), cx)?;
            if !status.is_undefined() {
                result.status = status.to_uint16(cx)?;
            }
            let text = dict.get(js_string!("statusText"), cx)?;
            if !text.is_undefined() {
                result.text = byte_string(&text, cx)?;
            }
        }
        Ok(result)
    }
    fn build(self, body: JsValue, mime: &str, cx: &mut Context) -> JsResult<Response> {
        if !(200..=599).contains(&self.status) {
            return Err(status_error().into());
        }
        if !valid_reason(&self.text) {
            return Err(invalid().into());
        }
        let headers = Headers::response(self.fields, mime)?;
        if !body.is_null() && null_status(self.status) {
            return Err(invalid().into());
        }
        body::check(&body)?;
        Ok(Response {
            status: self.status,
            url: String::new(),
            redirected: false,
            kind: "default".into(),
            text: self.text,
            headers: Headers::from_data(headers, cx)?,
            body,
        })
    }
}

#[derive(JsData, Trace, Finalize, Clone)]
pub(super) struct Response {
    url: String,
    redirected: bool,
    kind: String,
    status: u16,
    text: String,
    headers: JsObject,
    body: JsValue,
}

pub(super) struct Received {
    pub cors: bool,
    pub url: String,
    pub redirected: bool,
    pub status: u16,
    pub text: String,
    pub fields: Vec<(String, String)>,
    pub bytes: Option<Vec<u8>>,
}
impl Received {
    pub fn build(
        self,
        stream: Option<JsValue>,
        signal: &JsObject,
        cx: &mut Context,
    ) -> JsResult<JsValue> {
        let body = match self.bytes {
            Some(bytes) if !null_status(self.status) && self.status != 0 => {
                let body = body::from_bytes(bytes, cx)?;
                crate::blob::streams::network::attach_buffered(&body, signal, cx)?;
                body
            }
            _ => stream.unwrap_or_else(JsValue::null),
        };
        let headers = Headers::from_data(Headers::received(self.fields)?, cx)?;
        let kind = if self.status == 0 {
            "opaqueredirect"
        } else if self.cors {
            "cors"
        } else {
            "basic"
        }
        .into();
        Ok(Response::from_data(
            Response {
                url: self.url,
                redirected: self.redirected,
                status: self.status,
                text: self.text,
                headers,
                body,
                kind,
            },
            cx,
        )?
        .into())
    }
}

impl Response {
    fn object(this: &JsValue) -> JsResult<JsObject> {
        Ok(this
            .as_object()
            .filter(|o| o.is::<Self>())
            .ok_or_else(invalid)?)
    }
    fn factory(action: &str, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let (status, url) = match action {
            "error" => (0, None),
            "redirect" => {
                let raw = args
                    .first()
                    .ok_or_else(invalid)?
                    .to_string(cx)?
                    .to_std_string_lossy();
                let code = args.get_or_undefined(1);
                let status = if code.is_undefined() {
                    302
                } else {
                    code.to_uint16(cx)?
                };
                let location = resolve_url(&raw, cx)?;
                if !matches!(status, 301 | 302 | 303 | 307 | 308) {
                    return Err(status_error().into());
                }
                (status, Some(location.to_string()))
            }
            "json" => {
                let data = args.first().ok_or_else(invalid)?;
                let init = Init::parse(args.get_or_undefined(1), cx)?;
                let stringify = cx.get_data::<JsonMethods>().unwrap().stringify.clone();
                let encoded =
                    stringify.call(&JsValue::undefined(), std::slice::from_ref(data), cx)?;
                if encoded.is_undefined() {
                    return Err(invalid().into());
                }
                let (stream, _) = body::extract(&encoded, cx)?;
                let response = init.build(stream, "application/json", cx)?;
                return Ok(Self::from_data(response, cx)?.into());
            }
            _ => unreachable!(),
        };
        let headers = Headers::from_data(Headers::immutable(url), cx)?;
        Ok(Self::from_data(
            Self {
                status,
                url: String::new(),
                redirected: false,
                kind: if status == 0 { "error" } else { "default" }.into(),
                headers,
                text: String::new(),
                body: JsValue::null(),
            },
            cx,
        )?
        .into())
    }
    fn get(this: &JsValue, key: &str) -> JsResult<JsValue> {
        let obj = Self::object(this)?;
        let data = obj.downcast_ref::<Self>().unwrap();
        Ok(match key {
            "status" => data.status.into(),
            "statusText" => JsString::from(data.text.as_str()).into(),
            "ok" => (200..=299).contains(&data.status).into(),
            "type" => JsString::from(data.kind.as_str()).into(),
            "url" => JsString::from(data.url.as_str()).into(),
            "redirected" => data.redirected.into(),
            "headers" => data.headers.clone().into(),
            "body" => data.body.clone(),
            "bodyUsed" => body::used(&data.body).into(),
            _ => unreachable!(),
        })
    }
    fn duplicate(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let obj = Self::object(this)?;
        let mut copy = obj.downcast_ref::<Self>().unwrap().clone();
        let [first, second] = body::split(&copy.body, cx)?;
        let headers = copy.headers.downcast_ref::<Headers>().unwrap().clone();
        copy.headers = Headers::from_data(headers, cx)?;
        obj.downcast_mut::<Self>().unwrap().body = first;
        copy.body = second;
        Ok(Self::from_data(copy, cx)?.into())
    }
}

impl Body for Response {
    fn parts(&self) -> (JsValue, JsObject) {
        (self.body.clone(), self.headers.clone())
    }
}

impl Class for Response {
    const NAME: &'static str = "Response";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let init = Init::parse(args.get_or_undefined(1), cx)?;
        let (body, mime) = body::extract(args.get_or_undefined(0), cx)?;
        init.build(body, &mime, cx)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for key in [
            "type",
            "url",
            "redirected",
            "status",
            "ok",
            "statusText",
            "headers",
            "body",
            "bodyUsed",
        ] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| Self::get(this, key)),
            )
            .name(JsString::from(format!("get {key}")))
            .build();
            class.accessor(
                JsString::from(key),
                Some(get),
                None,
                Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
            );
        }
        for (method, len) in [("error", 0), ("redirect", 1), ("json", 1)] {
            class.static_method(
                JsString::from(method),
                len,
                NativeFunction::from_copy_closure(move |_, args, cx| {
                    Self::factory(method, args, cx)
                }),
            );
        }
        Self::install_body(class);
        class.method(
            js_string!("clone"),
            0,
            NativeFunction::from_fn_ptr(Self::duplicate),
        );
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("Response"),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}

#[test]
#[ignore = "run via upstream/compare-response.sh"]
fn blink_response_status() {
    let data = std::fs::read(std::env::var("BLINK_RESPONSE_VECTORS").unwrap()).unwrap();
    let mut it = data.into_iter();
    for unit in 0..=u16::MAX {
        let reason = String::from_utf16_lossy(&[unit]);
        assert_eq!(Some(null_status(unit) as u8), it.next(), "status {unit}");
        assert_eq!(
            Some(valid_reason(&reason) as u8),
            it.next(),
            "reason U+{unit:04X}"
        );
    }
    assert_eq!(it.next(), None);
    println!("Blink matched 65536 null-body status decisions and 65536 single-unit reason phrases");
}
