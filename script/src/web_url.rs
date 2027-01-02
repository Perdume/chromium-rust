// Blink core/url/url.cc and url_utils*.cc expose the URL record through
// Web IDL. The underlying parser and component setters are rust-url.
use boa_engine::{
    Context, JsArgs, JsData, JsNativeError, JsResult, JsString, JsValue, NativeFunction,
    class::{Class, ClassBuilder},
    js_string,
    object::FunctionObjectBuilder,
    property::Attribute,
};
use boa_gc::{Finalize, Trace};
use url::{Url, quirks};
mod form;
mod init;
mod params;
pub(crate) use params::{FormEntries, decode_form, encode_body, form_query, is_form_data};

#[derive(Trace, Finalize, JsData)]
struct WebUrl {
    #[unsafe_ignore_trace]
    url: Url,
    params: Option<boa_engine::object::JsObject>,
}

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid URL")
}

fn parse(args: &[JsValue], cx: &mut Context) -> JsResult<Result<Url, JsNativeError>> {
    let input = args
        .first()
        .ok_or_else(|| JsNativeError::typ().with_message("A URL is required"))?
        .to_string(cx)?
        .to_std_string_lossy();
    let base = args.get_or_undefined(1);
    let result = if base.is_undefined() {
        Url::parse(&input)
    } else {
        let base = base.to_string(cx)?.to_std_string_lossy();
        let Ok(url) = Url::parse(&base) else {
            return Ok(Err(JsNativeError::typ().with_message("Invalid base URL")));
        };
        url.join(&input)
    };
    Ok(result.map_err(|_| invalid()))
}

fn receiver() -> JsNativeError {
    JsNativeError::typ().with_message("Illegal invocation")
}

fn read(this: &JsValue, name: &str) -> JsResult<JsValue> {
    let obj = this.as_object().ok_or_else(receiver)?;
    let record = obj.downcast_ref::<WebUrl>().ok_or_else(receiver)?;
    component(&record.url, name)
}

// Read-only components shared by URL and the document's Location snapshot.
// Navigation creates a new realm. This is independent of any <base> element.
pub(crate) fn location(raw: &str, cx: &mut Context) -> JsResult<boa_engine::JsObject> {
    let url = Url::parse(raw).unwrap_or_else(|_| Url::parse("about:blank").unwrap());
    let mut location = boa_engine::object::ObjectInitializer::new(cx);
    for name in [
        "href", "origin", "protocol", "host", "hostname", "port", "pathname", "search", "hash",
    ] {
        location.property(
            JsString::from(name),
            component(&url, name)?,
            Attribute::ENUMERABLE,
        );
    }
    let href = JsString::from(url.as_str());
    Ok(location
        .property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("Location"),
            Attribute::empty(),
        )
        .function(
            NativeFunction::from_copy_closure_with_captures(
                |_, _, url: &JsString, _| Ok(url.clone().into()),
                href,
            ),
            js_string!("toString"),
            0,
        )
        .build())
}
fn component(url: &Url, name: &str) -> JsResult<JsValue> {
    let text = match name {
        "href" => quirks::href(url),
        "origin" => return Ok(JsString::from(quirks::origin(url)).into()),
        "protocol" => quirks::protocol(url),
        "host" => quirks::host(url),
        "hostname" => quirks::hostname(url),
        "username" => quirks::username(url),
        "password" => quirks::password(url),
        "port" => quirks::port(url),
        "pathname" => quirks::pathname(url),
        "search" => quirks::search(url),
        "hash" => quirks::hash(url),
        _ => unreachable!(),
    };
    Ok(JsString::from(text).into())
}

// Chromium 156 keeps trailing spaces in an opaque path when the final
// query or fragment is cleared. rust-url would strip them at that point.
// See url_canon_pathurl.cc and urlsearchparams-delete.any-expected.txt.
fn set_suffix(url: &mut Url, component: &str, value: &str) {
    let path = (url.cannot_be_a_base() && url.path().ends_with(' ')).then(|| url.path().to_owned());
    match component {
        "search" => quirks::set_search(url, if value == "?" { "" } else { value }),
        "hash" => quirks::set_hash(url, value),
        _ => unreachable!(),
    }
    if let Some(path) = path
        && url.path() != path
    {
        url.set_path(&path)
    }
}

fn write(this: &JsValue, name: &str, arg: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    let obj = this
        .as_object()
        .filter(|obj| obj.is::<WebUrl>())
        .ok_or_else(receiver)?;
    // Conversion can invoke author JS, including setters on this URL.
    let text = arg.to_string(cx)?.to_std_string_lossy();
    let mut record = obj.downcast_mut::<WebUrl>().ok_or_else(receiver)?;
    let url = &mut record.url;
    match name {
        "href" => quirks::set_href(url, &text).map_err(|_| invalid())?,
        "protocol" => {
            let _ = quirks::set_protocol(url, &text);
        }
        "host" => {
            let _ = quirks::set_host(url, &text);
        }
        "hostname" => {
            let _ = quirks::set_hostname(url, &text);
        }
        "username" => {
            let _ = quirks::set_username(url, &text);
        }
        "password" => {
            let _ = quirks::set_password(url, &text);
        }
        "port" => {
            let _ = quirks::set_port(url, &text);
        }
        "pathname" => quirks::set_pathname(url, &text),
        "search" | "hash" => set_suffix(url, name, &text),
        _ => unreachable!(),
    }
    match name {
        "href" => params::refresh(&record, record.url.query().unwrap_or_default()),
        "search" => params::refresh(&record, text.strip_prefix('?').unwrap_or(&text)),
        _ => {}
    }
    Ok(JsValue::undefined())
}

impl Class for WebUrl {
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    const NAME: &'static str = "URL";
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self {
            url: parse(args, cx)??,
            params: None,
        })
    }

    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class
            .static_method(
                js_string!("canParse"),
                1,
                NativeFunction::from_fn_ptr(|_, args, cx| Ok(parse(args, cx)?.is_ok().into())),
            )
            .static_method(
                js_string!("parse"),
                1,
                NativeFunction::from_fn_ptr(|_, args, cx| match parse(args, cx)? {
                    Ok(url) => Ok(Self::from_data(Self { url, params: None }, cx)?.into()),
                    Err(_) => Ok(JsValue::null()),
                }),
            );
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(params::search_params),
        )
        .build();
        class.accessor(
            js_string!("searchParams"),
            Some(getter),
            None,
            Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
        );
        class.property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("URL"),
            Attribute::CONFIGURABLE,
        );
        for name in ["toString", "toJSON"] {
            class.method(
                JsString::from(name),
                0,
                NativeFunction::from_fn_ptr(|this, _, _| read(this, "href")),
            );
        }
        for name in [
            "href", "origin", "protocol", "username", "password", "host", "hostname", "port",
            "pathname", "search", "hash",
        ] {
            let realm = class.context().realm();
            let getter = FunctionObjectBuilder::new(
                realm,
                NativeFunction::from_copy_closure(move |this, _, _| read(this, name)),
            )
            .build();
            let setter = (name != "origin").then(|| {
                FunctionObjectBuilder::new(
                    realm,
                    NativeFunction::from_copy_closure(move |this, args, cx| {
                        write(this, name, args.get_or_undefined(0), cx)
                    }),
                )
                .length(1)
                .build()
            });
            class.accessor(
                JsString::from(name),
                Some(getter),
                setter,
                Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
            );
        }
        Ok(())
    }
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    params::install(cx)?;
    cx.register_global_class::<WebUrl>()?;
    let url = cx.global_object().get(js_string!("URL"), cx)?;
    cx.register_global_property(
        js_string!("webkitURL"),
        url,
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}
