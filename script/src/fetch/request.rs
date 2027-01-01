// Blink core/fetch/request.cc, RequestInit and FetchRequestData.
// The loader is separate from these constructors. No URL is opened here.
pub(crate) mod loader;
use super::{
    headers::{Guard, Headers},
    *,
};
use crate::events::abort;
use boa_engine::{JsArgs, JsData, JsSymbol, object::FunctionObjectBuilder, property::Attribute};
use boa_gc::{Finalize, Trace};

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid Request argument or receiver")
}

#[derive(Clone)]
struct Settings {
    url: String,
    method: String,
    mode: String,
    credentials: String,
    cache: String,
    redirect: String,
    referrer: String,
    policy: String,
    integrity: JsString,
    keepalive: bool,
    streaming: bool,
    priority: String,
    target: String,
}

impl Settings {
    fn from_url(raw: &str, cx: &Context) -> JsResult<Self> {
        let url = resolve_url(raw, cx)?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(invalid().into());
        }
        Ok(Self {
            url: url.to_string(),
            method: "GET".into(),
            mode: "cors".into(),
            credentials: "same-origin".into(),
            cache: "default".into(),
            redirect: "follow".into(),
            referrer: "about:client".into(),
            policy: String::new(),
            integrity: js_string!(""),
            keepalive: false,
            streaming: false,
            priority: "auto".into(),
            target: "unknown".into(),
        })
    }

    fn apply(&mut self, init: &mut Init, cx: &Context) -> JsResult<()> {
        if init.present {
            self.referrer = "about:client".into();
            self.policy.clear();
        }
        if let Some(raw) = &init.referrer {
            if raw.is_empty() {
                self.referrer.clear()
            } else {
                let url = resolve_url(raw, cx)?;
                if url::Url::parse(&crate::modules::document_url(cx))
                    .is_ok_and(|doc| doc.origin() == url.origin())
                {
                    self.referrer = url.to_string();
                }
            }
        }
        for (input, target) in [
            (&mut init.mode, &mut self.mode),
            (&mut init.credentials, &mut self.credentials),
            (&mut init.cache, &mut self.cache),
            (&mut init.redirect, &mut self.redirect),
            (&mut init.policy, &mut self.policy),
            (&mut init.priority, &mut self.priority),
            (&mut init.target, &mut self.target),
        ] {
            if let Some(value) = input.take() {
                *target = value
            }
        }
        if self.mode == "navigate" || (self.cache == "only-if-cached" && self.mode != "same-origin")
        {
            return Err(invalid().into());
        }
        if let Some(m) = init.method.take() {
            if !headers::token(&m) || policy::forbidden_method(&m) {
                return Err(invalid().into());
            }
            self.method = policy::normalize_method(m);
        }
        if self.mode == "no-cors" && !policy::simple_method(&self.method) {
            return Err(invalid().into());
        }
        if let Some(value) = init.keepalive {
            self.keepalive = value;
        }
        if let Some(value) = init.integrity.take() {
            self.integrity = value;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Init {
    present: bool,
    body: JsValue,
    cache: Option<String>,
    credentials: Option<String>,
    duplex: Option<String>,
    fields: Option<Vec<(String, String)>>,
    integrity: Option<JsString>,
    keepalive: Option<bool>,
    method: Option<String>,
    mode: Option<String>,
    priority: Option<String>,
    redirect: Option<String>,
    referrer: Option<String>,
    policy: Option<String>,
    signal: Option<Option<JsObject>>,
    target: Option<String>,
}

fn choice(
    obj: &JsObject,
    key: &str,
    allowed: &[&str],
    cx: &mut Context,
) -> JsResult<Option<String>> {
    let input = obj.get(JsString::from(key), cx)?;
    if input.is_undefined() {
        return Ok(None);
    }
    let value = input.to_string(cx)?.to_std_string_lossy();
    if !allowed.contains(&value.as_str()) {
        return Err(invalid().into());
    }
    Ok(Some(value))
}

impl Init {
    fn parse(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        if value.is_null_or_undefined() {
            return Ok(Self::default());
        }
        let obj = value.as_object().ok_or_else(invalid)?;
        // Convert members in Web IDL order, prior to URL and HTTP validation.
        let body = obj.get(js_string!("body"), cx)?;
        let cache = choice(
            &obj,
            "cache",
            &[
                "default",
                "no-store",
                "reload",
                "no-cache",
                "force-cache",
                "only-if-cached",
            ],
            cx,
        )?;
        let credentials = choice(&obj, "credentials", &["omit", "same-origin", "include"], cx)?;
        let duplex = choice(&obj, "duplex", &["half"], cx)?;
        let h = obj.get(js_string!("headers"), cx)?;
        let fields = (!h.is_undefined())
            .then(|| crate::sequence::string_pairs(&h, cx, byte_string))
            .transpose()?;
        let i = obj.get(js_string!("integrity"), cx)?;
        let integrity = (!i.is_undefined()).then(|| i.to_string(cx)).transpose()?;
        let keep = obj.get(js_string!("keepalive"), cx)?;
        let keepalive = (!keep.is_undefined()).then(|| keep.to_boolean());
        let m = obj.get(js_string!("method"), cx)?;
        let method = (!m.is_undefined())
            .then(|| byte_string(&m, cx))
            .transpose()?;
        let mode = choice(
            &obj,
            "mode",
            &["navigate", "same-origin", "no-cors", "cors"],
            cx,
        )?;
        let priority = choice(&obj, "priority", &["low", "high", "auto"], cx)?;
        let redirect = choice(&obj, "redirect", &["follow", "error", "manual"], cx)?;
        let r = obj.get(js_string!("referrer"), cx)?;
        let referrer = (!r.is_undefined())
            .then(|| r.to_string(cx).map(|s| s.to_std_string_lossy()))
            .transpose()?;
        let policy = choice(
            &obj,
            "referrerPolicy",
            &[
                "",
                "no-referrer",
                "no-referrer-when-downgrade",
                "same-origin",
                "origin",
                "strict-origin",
                "origin-when-cross-origin",
                "strict-origin-when-cross-origin",
                "unsafe-url",
            ],
            cx,
        )?;
        let signal = obj.get(js_string!("signal"), cx)?;
        let signal = if signal.is_undefined() {
            None
        } else if signal.is_null() {
            Some(None)
        } else {
            Some(abort::check(signal)?)
        };
        let target = choice(
            &obj,
            "targetAddressSpace",
            &["loopback", "local", "private", "public", "unknown"],
            cx,
        )?;
        let present = !body.is_undefined()
            || cache.is_some()
            || credentials.is_some()
            || duplex.is_some()
            || fields.is_some()
            || integrity.is_some()
            || keepalive.is_some()
            || method.is_some()
            || mode.is_some()
            || priority.is_some()
            || redirect.is_some()
            || referrer.is_some()
            || policy.is_some()
            || signal.is_some()
            || target.is_some();
        Ok(Self {
            present,
            body,
            cache,
            credentials,
            duplex,
            fields,
            integrity,
            keepalive,
            method,
            mode,
            priority,
            redirect,
            referrer,
            policy,
            signal,
            target,
        })
    }
}

#[derive(Clone, Trace, Finalize, JsData)]
pub(super) struct Request {
    #[unsafe_ignore_trace]
    settings: Settings,
    body: JsValue,
    headers: JsObject,
    signal: JsObject,
}

impl Body for Request {
    fn parts(&self) -> (JsValue, JsObject) {
        (self.body.clone(), self.headers.clone())
    }
}

impl Request {
    fn object(this: &JsValue) -> JsResult<JsObject> {
        Ok(this
            .as_object()
            .filter(|o| o.is::<Self>())
            .ok_or_else(invalid)?)
    }
    fn get(this: &JsValue, key: &str) -> JsResult<JsValue> {
        let obj = Self::object(this)?;
        let r = obj.downcast_ref::<Self>().unwrap();
        let settings = &r.settings;
        let text = match key {
            "url" => settings.url.as_str(),
            "method" => &settings.method,
            "mode" => &settings.mode,
            "credentials" => &settings.credentials,
            "cache" => &settings.cache,
            "redirect" => &settings.redirect,
            "referrer" => &settings.referrer,
            "referrerPolicy" => &settings.policy,
            "targetAddressSpace" => &settings.target,
            "destination" => "",
            "duplex" => "half",
            "integrity" => return Ok(settings.integrity.clone().into()),
            "keepalive" => return Ok(settings.keepalive.into()),
            "isHistoryNavigation" | "isReloadNavigation" => return Ok(false.into()),
            "headers" => return Ok(r.headers.clone().into()),
            "signal" => return Ok(r.signal.clone().into()),
            "body" => return Ok(r.body.clone()),
            "bodyUsed" => return Ok(body::used(&r.body).into()),
            _ => unreachable!(),
        };
        Ok(JsString::from(text).into())
    }

    fn duplicate(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let obj = Self::object(this)?;
        let mut copy = obj.downcast_ref::<Self>().unwrap().clone();
        let [first, second] = body::split_request(&copy.body, copy.settings.streaming, cx)?;
        let headers = copy.headers.downcast_ref::<Headers>().unwrap().clone();
        copy.headers = Headers::from_data(headers, cx)?;
        copy.signal = abort::follow(Some(&copy.signal), cx)?;
        obj.downcast_mut::<Self>().unwrap().body = first;
        copy.body = second;
        Ok(Self::from_data(copy, cx)?.into())
    }
}

impl Class for Request {
    const NAME: &'static str = "Request";
    const LENGTH: usize = 1;
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let input = args.first().ok_or_else(invalid)?;
        let source = input.as_object().filter(|o| o.is::<Self>());
        let url = if source.is_none() {
            input.to_string(cx)?.to_std_string_lossy()
        } else {
            String::new()
        };
        let mut init = Init::parse(args.get_or_undefined(1), cx)?;
        let (mut settings, original, fields, parent) = if let Some(obj) = &source {
            let request = obj.downcast_ref::<Self>().unwrap();
            let fields = request
                .headers
                .downcast_ref::<Headers>()
                .unwrap()
                .snapshot();
            (
                request.settings.clone(),
                request.body.clone(),
                fields,
                Some(request.signal.clone()),
            )
        } else {
            (Settings::from_url(&url, cx)?, JsValue::null(), vec![], None)
        };
        settings.apply(&mut init, cx)?;
        let guard = if settings.mode == "no-cors" {
            Guard::NoCors
        } else {
            Guard::Request
        };
        let mut headers = Headers::fill(guard, init.fields.unwrap_or(fields))?;
        let replace = !init.body.is_null_or_undefined();
        if (replace || !original.is_null()) && matches!(settings.method.as_str(), "GET" | "HEAD") {
            return Err(invalid().into());
        }
        let body = if replace {
            settings.streaming = body::is_stream(&init.body);
            if settings.streaming && (init.keepalive == Some(true) || init.duplex.is_none()) {
                return Err(invalid().into());
            }
            let (body, mime) = body::extract(&init.body, cx)?;
            headers.set_mime(&mime)?;
            body
        } else {
            original.clone()
        };
        body::check(&body)?;
        if settings.streaming && settings.mode == "no-cors" {
            return Err(invalid().into());
        }
        let signal = abort::follow(init.signal.unwrap_or(parent).as_ref(), cx)?;
        let headers = Headers::from_data(headers, cx)?;
        if let Some(obj) = source
            && !original.is_null()
        {
            let spent = body::spent(cx)?;
            obj.downcast_mut::<Self>().unwrap().body = spent;
        }
        Ok(Self {
            settings,
            headers,
            body,
            signal,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for key in [
            "url",
            "method",
            "headers",
            "mode",
            "credentials",
            "cache",
            "redirect",
            "referrer",
            "referrerPolicy",
            "integrity",
            "keepalive",
            "destination",
            "duplex",
            "targetAddressSpace",
            "isHistoryNavigation",
            "isReloadNavigation",
            "signal",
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
        Self::install_body(class);
        class.method(
            js_string!("clone"),
            0,
            NativeFunction::from_fn_ptr(Self::duplicate),
        );
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("Request"),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}
