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

#[derive(Trace, Finalize, JsData)]
struct WebUrl(#[unsafe_ignore_trace] Url);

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
    let url = &record.0;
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

fn write(this: &JsValue, name: &str, arg: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    let obj = this
        .as_object()
        .filter(|obj| obj.is::<WebUrl>())
        .ok_or_else(receiver)?;
    // Conversion can invoke author JS, including setters on this URL.
    let text = arg.to_string(cx)?.to_std_string_lossy();
    let mut record = obj.downcast_mut::<WebUrl>().ok_or_else(receiver)?;
    let url = &mut record.0;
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
        "search" => quirks::set_search(url, &text),
        "hash" => quirks::set_hash(url, &text),
        _ => unreachable!(),
    }
    Ok(JsValue::undefined())
}

impl Class for WebUrl {
    const NAME: &'static str = "URL";
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self(parse(args, cx)??))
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
                    Ok(url) => Ok(Self::from_data(Self(url), cx)?.into()),
                    Err(_) => Ok(JsValue::null()),
                }),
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
    cx.register_global_class::<WebUrl>()?;
    let url = cx.global_object().get(js_string!("URL"), cx)?;
    cx.register_global_property(
        js_string!("webkitURL"),
        url,
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}
