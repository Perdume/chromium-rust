// HTMLImageElement and ImageLoader. See upstream/NOTICES. The host keeps
// ownership of parser-selected network resources. Script-created requests
// use the host's same-origin Fetch path and never see opaque response bytes.
use super::*;
use boa_engine::{builtins::promise::ResolvingFunctions, object::builtins::JsPromise};
use image::RgbaImage;
use std::rc::Rc;

#[derive(Trace, Finalize, Default)]
pub(super) struct Image {
    encoded: Option<String>,
    generation: u64,
    current: JsString,
    natural: (u32, u32),
    loading: bool,
    broken: bool,
    dirty: bool,
    waiters: Vec<ResolvingFunctions>,
    #[unsafe_ignore_trace]
    pixels: Option<Rc<RgbaImage>>,
}
pub(in crate::events) fn is_image(o: &JsObject) -> bool {
    o.downcast_ref::<Target>()
        .is_some_and(|t| t.dom.as_ref().is_some_and(|n| n.image.is_some()))
}
fn with<T>(o: &JsObject, f: impl FnOnce(&Image) -> T) -> T {
    get(o, |n| f(n.image.as_ref().unwrap()))
}
fn edit<T>(o: &JsObject, f: impl FnOnce(&mut Image) -> T) -> T {
    update(o, |n| f(n.image.as_mut().unwrap()))
}

pub(super) fn install(proto: &JsObject, cx: &mut Context) -> JsResult<()> {
    let factory = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(construct))
        .name("Image")
        .constructor(true)
        .build();
    factory.define_property_or_throw(
        js_string!("prototype"),
        PropertyDescriptor::builder()
            .value(proto.clone())
            .writable(false)
            .configurable(false),
        cx,
    )?;
    cx.register_global_property(
        js_string!("Image"),
        factory,
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}
fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if target.is_undefined() {
        return Err(invalid("Expected new Image()"));
    }
    let doc = cx
        .global_object()
        .get(js_string!("document"), cx)?
        .as_object();
    let img = element("img", doc, cx);
    for (key, arg) in ["width", "height"].into_iter().zip(args) {
        if !arg.is_undefined() {
            set_attr(
                &img,
                key.into(),
                Some(JsString::from(arg.to_u32(cx)?.to_string())),
            );
        }
    }
    Ok(img.into())
}
pub(super) fn property(o: &JsObject, key: &str) -> JsResult<JsValue> {
    if !is_image(o) {
        return Err(invalid("Expected HTMLImageElement"));
    }
    let (w, h) = with(o, |s| s.natural);
    Ok(match key {
        "width" | "height" => canvas::attribute_size(o, key)
            .unwrap_or(if key == "width" { w } else { h })
            .into(),
        "naturalWidth" => w.into(),
        "naturalHeight" => h.into(),
        "currentSrc" => with(o, |s| s.current.clone()).into(),
        "complete" => {
            (!with(o, |s| s.loading) || attr(o, "src").is_some_and(|s| s.is_empty())).into()
        }
        _ => unreachable!(),
    })
}

fn settle(callbacks: Vec<ResolvingFunctions>, ok: bool, cx: &mut Context) -> JsResult<()> {
    for cb in callbacks {
        if ok {
            cb.resolve.call(&JsValue::undefined(), &[], cx)?;
        } else {
            let reason = event::exception("EncodingError", cx)?.into_opaque(cx)?;
            cb.reject.call(&JsValue::undefined(), &[reason], cx)?;
        }
    }
    Ok(())
}
pub(super) fn decode(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if !is_image(o) {
        return Ok(JsPromise::reject(invalid("Expected HTMLImageElement"), cx)?.into());
    }
    let (promise, cb) = JsPromise::new_pending(cx);
    if with(o, |s| s.loading) {
        edit(o, |s| s.waiters.push(cb));
    } else {
        let generation = with(o, |s| s.generation);
        let node = o.clone();
        crate::timers::queue_task(cx, move |cx| {
            let valid = with(&node, |s| s.generation == generation && s.natural.0 != 0);
            settle(vec![cb.clone()], valid, cx)?;
            Ok(JsValue::undefined())
        });
    }
    Ok(promise.into())
}

pub(crate) fn selected(
    o: &JsObject,
    url: &str,
    encoded: Option<&str>,
    failed: bool,
    w: u32,
    h: u32,
    cx: &mut Context,
) -> JsResult<()> {
    if !is_image(o) || with(o, |s| s.generation != 0) {
        return Ok(());
    }
    let loaded = edit(o, |s| {
        let loaded = if failed {
            !s.broken || s.current != url
        } else {
            w != 0 && h != 0 && (s.natural.0 == 0 || s.current != url)
        };
        if s.current != url || failed {
            s.pixels = None;
            s.encoded = None;
        }
        if let Some(bytes) = encoded {
            s.encoded = Some(bytes.to_owned());
            s.pixels = None;
        }
        s.broken = failed;
        s.current = JsString::from(url);
        s.natural = if failed { (0, 0) } else { (w, h) };
        s.loading = !url.is_empty() && !failed && (w == 0 || h == 0);
        loaded
    });
    if loaded {
        let node = o.clone();
        let url = JsString::from(url);
        crate::timers::queue_task(cx, move |cx| {
            if with(&node, |s| {
                s.generation == 0 && s.current == url && s.broken == failed
            }) {
                settle(edit(&node, |s| std::mem::take(&mut s.waiters)), !failed, cx)?;
                emit(&node, &node, if failed { "error" } else { "load" }, cx)?;
            }
            Ok(JsValue::undefined())
        });
    }
    Ok(())
}
pub(super) fn changed(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    let url = attr(o, "src").map(|v| {
        if v.is_empty() {
            return String::new();
        }
        let raw = v.to_std_string_lossy();
        let base = owner(o).and_then(|doc| url::Url::parse(&scripts::base_uri(&doc, cx)).ok());
        url::Url::options()
            .base_url(base.as_ref())
            .parse(&raw)
            .map(String::from)
            .unwrap_or_default()
    });

    crate::fetch::cancel_image(o, cx);
    let (generation, waiters) = edit(o, |s| {
        let mut old = std::mem::take(s);
        s.generation = old.generation + 1;
        s.loading = url.is_some();
        s.dirty = true;
        (s.generation, std::mem::take(&mut old.waiters))
    });
    settle(waiters, false, cx)?;
    let Some(url) = url else { return Ok(()) };
    let node = o.clone();
    crate::timers::queue_task(cx, move |cx| {
        if with(&node, |s| s.generation != generation) {
            return Ok(JsValue::undefined());
        }
        let source = url.split('#').next().unwrap();
        if (source.starts_with("https://") || source.starts_with("http://"))
            && crate::fetch::request_image(&node, generation, &url, cx)
        {
            return Ok(JsValue::undefined());
        }
        let bytes = (source.len() <= 5_000_000)
            .then(|| {
                data_url::DataUrl::process(source)
                    .ok()?
                    .decode_to_vec()
                    .ok()
            })
            .flatten();
        finish(
            &node,
            generation,
            &url,
            bytes.as_ref().map(|b| b.0.as_slice()),
            cx,
        )?;
        Ok(JsValue::undefined())
    });
    Ok(())
}

pub(crate) fn finish(
    o: &JsObject,
    generation: u64,
    url: &str,
    bytes: Option<&[u8]>,
    cx: &mut Context,
) -> JsResult<()> {
    if with(o, |s| s.generation != generation) {
        return Ok(());
    }
    let image = bytes.and_then(|b| bitmap::pixels::decode(b, true));
    let success = image.is_some();
    let waiters = edit(o, |s| {
        s.current = JsString::from(url);
        s.loading = false;
        s.broken = !success;
        if let Some(img) = image {
            s.natural = img.dimensions();
            s.pixels = Some(Rc::new(img));
        }
        std::mem::take(&mut s.waiters)
    });
    settle(waiters, success, cx)?;
    emit(o, o, if success { "load" } else { "error" }, cx)
}
pub(super) fn unavailable(o: &JsObject) -> bool {
    with(o, |s| !s.broken && s.natural.0 == 0)
}
pub(in crate::events) fn snapshot(o: &JsObject, cx: &mut Context) -> JsResult<Rc<RgbaImage>> {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    // Most parser-created images never participate in a canvas draw.
    let data_url = with(o, |s| {
        s.generation == 0
            && s.pixels.is_none()
            && s.natural.0 != 0
            && s.current.starts_with(js_string!("data:").as_str())
    });
    if data_url {
        let url = with(o, |s| s.current.to_std_string_lossy());
        let pixels = data_url::DataUrl::process(&url)
            .ok()
            .and_then(|data| data.decode_to_vec().ok())
            .and_then(|(bytes, _)| bitmap::pixels::decode(&bytes, true));
        edit(o, |s| s.pixels = pixels.map(Rc::new));
    }
    if let Some(encoded) = edit(o, |s| s.encoded.take()) {
        let pixels = BASE64_STANDARD
            .decode(encoded)
            .ok()
            .and_then(|bytes| bitmap::pixels::decode(&bytes, true));
        edit(o, |s| s.pixels = pixels.map(Rc::new));
    }
    if let Some(p) = with(o, |s| s.pixels.clone()) {
        return Ok(p);
    }
    Err(event::exception(
        if with(o, |s| s.natural.0 != 0) {
            "SecurityError"
        } else {
            "InvalidStateError"
        },
        cx,
    )?)
}
pub(super) fn frame(o: &JsObject, remaining: &mut usize) -> JsResult<Option<serde_json::Value>> {
    edit(o, |s| {
        if !s.dirty || s.loading {
            return Ok(None);
        }
        let frame = canvas::serialize_frame(s.pixels.as_deref(), remaining)?;
        s.dirty = false;
        Ok(Some(frame))
    })
}
