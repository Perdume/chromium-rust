// Blink CSS Font Loading. See upstream/NOTICES. The script worker never
// opens font files or sockets. URL responses go through the host Fetch IPC.
mod collection;
mod css;
mod layout;
pub(crate) use layout::Layout;
mod set;
mod sfnt;
mod woff;
mod woff2;
use super::*;
use boa_engine::{JsSymbol, builtins::promise::ResolvingFunctions, object::builtins::JsPromise};
use css::Descriptors;
pub(in crate::events) use set::Set;
pub(crate) use set::install;
use set::{completed, observe, registry};
use std::rc::Rc;
const MAX_BYTES: usize = 4_000_000;

pub(super) struct Request {
    pub names: Vec<String>,
    pub weight: u16,
    pub italic: bool,
}
pub(super) struct WebFont {
    pub file: Rc<File>,
    pub ranges: Vec<cssparser::UnicodeRange>,
    pub features: Vec<harfrust::Feature>,
    pub scale: f32,
    pub ascent: Option<f32>,
    pub descent: Option<f32>,
}
impl WebFont {
    pub fn includes(&self, ch: char) -> bool {
        contains(&self.ranges, ch)
    }
}
fn contains(ranges: &[cssparser::UnicodeRange], ch: char) -> bool {
    ranges
        .iter()
        .any(|r| (r.start..=r.end).contains(&u32::from(ch)))
}
pub(crate) struct File {
    pub bytes: Vec<u8>,
    pub shape: harfrust::Font,
}
impl File {
    fn parse(bytes: Vec<u8>) -> Option<Rc<Self>> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let bytes = if bytes.starts_with(b"wOFF") {
            woff::decode(&bytes)?
        } else if bytes.starts_with(b"wOF2") {
            woff2::decode(&bytes)?
        } else {
            bytes
        };
        let bytes = if bytes.starts_with(b"ttcf") {
            collection::first(&bytes)?
        } else {
            bytes
        };
        check_face(skrifa::FontRef::new(&bytes).ok()?)?;
        let shape = harfrust::Font::new(bytes.clone(), 0)?;
        Some(Rc::new(Self { bytes, shape }))
    }
}
fn check_face(f: skrifa::FontRef<'_>) -> Option<()> {
    use skrifa::raw::TableProvider;
    if !(16..=16384).contains(&f.head().ok()?.units_per_em())
        || f.maxp().ok()?.num_glyphs() == 0
        || f.cmap().is_err()
        || f.hhea().is_err()
        || f.hmtx().is_err()
    {
        return None;
    }
    if !((f.glyf().is_ok() && f.loca(None).is_ok()) || f.cff().is_ok() || f.cff2().is_ok()) {
        return None;
    }
    Some(())
}

#[derive(JsData, Trace, Finalize)]
struct Face {
    id: u64,
    family: String,
    #[unsafe_ignore_trace]
    descriptors: Descriptors,
    urls: Vec<String>,
    loading: bool,
    #[unsafe_ignore_trace]
    file: Option<Rc<File>>,
    error: Option<JsValue>,
    promise: Option<JsPromise>,
    callbacks: Option<ResolvingFunctions>,
}
pub(in crate::events) fn face(value: &JsValue) -> JsResult<JsObject> {
    value
        .as_object()
        .filter(|o| o.is::<Face>())
        .ok_or_else(|| invalid("Expected FontFace"))
}
impl Face {
    fn new(family: String, descriptors: Descriptors, urls: Vec<String>) -> Self {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            family,
            descriptors,
            urls,
            loading: false,
            file: None,
            error: None,
            promise: None,
            callbacks: None,
        }
    }
    fn status(&self) -> &'static str {
        if self.file.is_some() {
            "loaded"
        } else if self.error.is_some() {
            "error"
        } else if self.loading {
            "loading"
        } else {
            "unloaded"
        }
    }
}
fn loaded(o: &JsObject, cx: &mut Context) -> JsResult<JsPromise> {
    if let Some(p) = o.downcast_ref::<Face>().unwrap().promise.clone() {
        return Ok(p);
    }
    let (p, callbacks) = JsPromise::new_pending(cx);
    let settled = {
        let mut f = o.downcast_mut::<Face>().unwrap();
        f.promise = Some(p.clone());
        if let Some(err) = &f.error {
            Some((callbacks.reject.clone(), err.clone()))
        } else if f.file.is_some() {
            Some((callbacks.resolve.clone(), o.clone().into()))
        } else {
            f.callbacks = Some(callbacks);
            None
        }
    };
    if let Some((cb, value)) = settled {
        cb.call(&JsValue::undefined(), &[value], cx)?;
    }
    Ok(p)
}
fn start(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    {
        let mut f = o.downcast_mut::<Face>().unwrap();
        if f.status() != "unloaded" {
            return Ok(());
        }
        f.loading = true;
    }
    observe(o, cx)?;
    let obj = o.clone();
    crate::timers::queue_task(cx, move |cx| {
        next_source(&obj, cx)?;
        Ok(JsValue::undefined())
    });
    Ok(())
}
fn next_source(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    loop {
        let url = o.downcast_mut::<Face>().unwrap().urls.pop();
        let Some(url) = url else {
            return settle(o, None, cx);
        };
        if url.starts_with("data:") {
            if url.len() <= 5_500_000
                && let Ok(data) = data_url::DataUrl::process(&url)
                && let Ok((bytes, _)) = data.decode_to_vec()
                && let Some(file) = File::parse(bytes)
            {
                return settle(o, Some(file), cx);
            }
        } else if (url.starts_with("https://") || url.starts_with("http://"))
            && crate::fetch::request_font(o, &url, cx)
        {
            return Ok(());
        }
    }
}
pub(crate) fn finish(o: &JsObject, bytes: Option<Vec<u8>>, cx: &mut Context) -> JsResult<()> {
    if let Some(file) = bytes.and_then(File::parse) {
        settle(o, Some(file), cx)
    } else {
        next_source(o, cx)
    }
}
fn settle(o: &JsObject, file: Option<Rc<File>>, cx: &mut Context) -> JsResult<()> {
    let err = if file.is_none() {
        Some(event::exception("NetworkError", cx)?.into_opaque(cx)?)
    } else {
        None
    };
    let callbacks = {
        let mut f = o.downcast_mut::<Face>().unwrap();
        f.loading = false;
        f.file = file;
        f.error = err.clone();
        f.urls.clear();
        f.callbacks.take()
    };
    if let Some(cb) = callbacks {
        if let Some(reason) = err {
            cb.reject.call(&JsValue::undefined(), &[reason], cx)?;
        } else {
            cb.resolve
                .call(&JsValue::undefined(), &[o.clone().into()], cx)?;
        }
    }
    completed(o, cx)
}
impl Class for Face {
    const NAME: &'static str = "FontFace";
    const LENGTH: usize = 2;
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let src = required(args, 1)?;
        let family = args[0].to_string(cx)?.to_std_string_lossy();
        let buffer = match src.as_object() {
            Some(obj) => crate::blob::source(obj, cx)?,
            None => None,
        };
        let source = if buffer.is_none() {
            Some(src.to_string(cx)?.to_std_string_lossy())
        } else {
            None
        };
        let mut descriptors = Descriptors::default();
        let mut valid = true;
        let options = args.get_or_undefined(2);
        if let Some(dict) = options.as_object() {
            for k in css::KEYS {
                let v = dict.get(JsString::from(k), cx)?;
                if !v.is_undefined() {
                    valid &= descriptors.set(k, &v.to_string(cx)?.to_std_string_lossy());
                }
            }
        } else if !options.is_null_or_undefined() {
            return Err(invalid("Expected FontFaceDescriptors"));
        }
        let mut f = Face::new(family, descriptors, vec![]);
        if let Some((buffer, range)) = buffer {
            if range.len() <= MAX_BYTES
                && let Some(data) = buffer.data().as_deref().and_then(|d| d.get(range))
            {
                f.file = File::parse(data.to_vec());
            }
            valid &= f.file.is_some();
        } else if let Some(src) = source {
            let doc = registry(cx).doc.clone();
            let base = url::Url::parse(&scripts::base_uri(&doc, cx)).ok();
            if let Some(urls) = css::sources(&src, base.as_ref()) {
                f.urls = urls
            } else {
                valid = false
            }
        }
        if !valid {
            f.file = None;
            f.error = Some(event::exception("SyntaxError", cx)?.into_opaque(cx)?);
        }
        Ok(f)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        for k in css::KEYS.into_iter().chain(["family", "loaded", "status"]) {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let o = face(this)?;
                    if k == "loaded" {
                        return Ok(loaded(&o, cx)?.into());
                    }
                    let f = o.downcast_ref::<Face>().unwrap();
                    if k == "family" {
                        return Ok(JsString::from(css::serialize(&f.family)).into());
                    }
                    Ok(JsString::from(match k {
                        "status" => f.status(),
                        _ => f.descriptors.get(k),
                    })
                    .into())
                }),
            )
            .build();
            let setter = if matches!(k, "loaded" | "status") {
                None
            } else {
                Some(
                    FunctionObjectBuilder::new(
                        class.context().realm(),
                        NativeFunction::from_copy_closure(move |this, args, cx| {
                            let o = face(this)?;
                            let value = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                            if k == "family" {
                                o.downcast_mut::<Face>().unwrap().family = value;
                            } else if !o.downcast_mut::<Face>().unwrap().descriptors.set(k, &value)
                            {
                                return Err(event::exception("SyntaxError", cx)?);
                            }
                            Ok(JsValue::undefined())
                        }),
                    )
                    .length(1)
                    .build(),
                )
            };
            class.accessor(JsString::from(k), Some(getter), setter, ACCESS);
        }
        class.method(
            js_string!("load"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                let o = face(this)?;
                start(&o, cx)?;
                Ok(loaded(&o, cx)?.into())
            }),
        );
        Ok(())
    }
}

// FontSelectionAlgorithm::WeightDistance, for integer CSS weights.
fn distance(request: u16, [lo, hi]: [u16; 2], [min, max]: [u16; 2]) -> u16 {
    if (lo..=hi).contains(&request) {
        return 0;
    }
    if (400..=500).contains(&request) {
        if lo > request && lo <= 500 {
            lo - request
        } else if hi < request {
            500 - hi
        } else {
            lo - min.min(request)
        }
    } else if request < 400 {
        if hi < request {
            request - hi
        } else {
            lo - min.min(request)
        }
    } else if lo > request {
        lo - request
    } else {
        max.max(request) - hi
    }
}
fn matches(set: &JsObject, query: &Request, text: &str) -> Vec<JsObject> {
    let s = set.downcast_ref::<Set>().unwrap();
    let mut matches = vec![];
    for name in &query.names {
        let mut candidates = vec![];
        let mut bounds = [1000, 1];
        for o in s.items.iter().rev() {
            let f = o.downcast_ref::<Face>().unwrap();
            if f.family.to_lowercase() != *name {
                continue;
            }
            let range = f.descriptors.weight();
            bounds = [bounds[0].min(range[0]), bounds[1].max(range[1])];
            candidates.push((o, range, f.descriptors.get("style") != "normal"));
        }
        let key = |w, i| (query.italic != i, distance(query.weight, w, bounds));
        let best = candidates.iter().map(|(_, w, i)| key(*w, *i)).min();
        for (o, w, i) in candidates {
            if Some(key(w, i)) != best || matches.contains(o) {
                continue;
            }
            let ranges = o.downcast_ref::<Face>().unwrap().descriptors.range();
            if text.chars().any(|ch| contains(&ranges, ch)) {
                matches.push(o.clone())
            }
        }
    }
    matches
}
pub(super) fn resolve(request: &Request, text: &str, cx: &mut Context) -> JsResult<Vec<WebFont>> {
    if request.names.is_empty() || cx.get_data::<set::Registry>().is_none() {
        return Ok(vec![]);
    }
    let set = set::refresh(cx)?;
    let mut result = vec![];
    for o in matches(&set, request, text) {
        start(&o, cx)?;
        let f = o.downcast_ref::<Face>().unwrap();
        if let Some(file) = &f.file {
            let d = &f.descriptors;
            result.push(WebFont {
                file: file.clone(),
                features: css::features(d.get("featureSettings")),
                scale: d.factor("sizeAdjust").unwrap_or(1.),
                ranges: d.range(),
                ascent: d.factor("ascentOverride"),
                descent: d.factor("descentOverride"),
            });
        }
    }
    Ok(result)
}

#[test]
#[ignore = "requires upstream/compare-fonts.sh"]
fn weight_vectors() {
    let bytes = std::fs::read(std::env::var("BLINK_FONT_VECTORS").unwrap()).unwrap();
    assert_eq!(bytes.len(), 100000 * 12);
    for row in bytes.as_chunks::<12>().0 {
        let [weight, a, b, lo, hi, result] =
            std::array::from_fn(|i| u16::from_ne_bytes([row[i * 2], row[i * 2 + 1]]));
        assert_eq!(
            distance(weight, [a, b], [lo, hi]),
            result,
            "weight={weight}, {a}..{b}, {lo}..{hi}"
        );
    }
    println!("Blink matched 100000 CSS font weight distances");
}
