// Blink GlobalFetch and FetchManager. Only the host owns HTTP sockets.
// Abort and completion race to remove a single entry in this realm.
use super::*;
use crate::{blob::streams::network, fetch::response::Received};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use boa_engine::builtins::promise::ResolvingFunctions;
use serde_json::{Value, json};
use std::collections::HashMap;

enum ResourceKind {
    Image(u64),
    Font,
}
struct Resource {
    element: JsObject,
    kind: ResourceKind,
    url: String,
    body: Option<Vec<u8>>,
}

struct Pending {
    functions: ResolvingFunctions,
    signal: JsObject,
    hook: JsObject,
}

#[derive(Default)]
struct Registry {
    network: bool,
    serial: u64,
    pending: HashMap<u64, Pending>,
    resources: HashMap<u64, Resource>,
    transfers: HashMap<u64, JsValue>,
    outgoing: Vec<(usize, Value)>,
}

fn registry(cx: &mut Context) -> &mut Registry {
    cx.host_defined_mut().get_mut::<Registry>().unwrap()
}

pub(crate) fn install(cx: &mut Context) -> JsResult<()> {
    cx.insert_data(Registry::default());
    cx.register_global_builtin_callable(js_string!("fetch"), 1, NativeFunction::from_fn_ptr(fetch))
}

fn failed() -> boa_engine::JsError {
    JsNativeError::typ().with_message("Failed to fetch").into()
}

fn fetch(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let result =
        Request::data_constructor(&JsValue::undefined(), args, cx).and_then(|req| start(req, cx));
    match result {
        Ok(p) => Ok(p.into()),
        Err(err) => Ok(JsPromise::reject(err, cx)?.into()),
    }
}

fn start(req: Request, cx: &mut Context) -> JsResult<JsPromise> {
    let state = registry(cx);
    if state.full() {
        return Err(failed());
    }
    state.serial += 1;
    let id = state.serial;
    let (promise, functions) = JsPromise::new_pending(cx);
    let hook: JsObject = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(move |_, args, cx| {
            let state = registry(cx);
            if let Some(p) = state.pending.remove(&id) {
                state.outgoing.retain(|(_, r)| r["id"] != id);
                p.functions.reject.call(&JsValue::undefined(), args, cx)?;
            }
            Ok(JsValue::undefined())
        }),
    )
    .build()
    .into();
    if let Some(reason) = abort::add_algorithm(&req.signal, hook.clone()) {
        functions
            .reject
            .call(&JsValue::undefined(), &[reason], cx)?;
        return Ok(promise);
    }
    registry(cx).pending.insert(
        id,
        Pending {
            functions,
            signal: req.signal.clone(),
            hook,
        },
    );
    let settings = req.settings.clone();
    let url = settings.url.split('#').next().unwrap().to_owned();
    let integrity = settings.integrity.to_std_string_lossy();
    if url.starts_with("data:") && integrity.is_empty() && url.len() <= 5_000_000 {
        crate::timers::queue_task(cx, move |cx| {
            if registry(cx).pending.contains_key(&id) {
                let result = data_response(&url, settings.method == "HEAD").ok_or_else(failed);
                complete(id, result, cx)?;
            }
            Ok(JsValue::undefined())
        });
    } else if registry(cx).network
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !settings.streaming
        && settings.cache != "only-if-cached"
        && url.len() <= 65536
    {
        let fields = req.headers.downcast_ref::<Headers>().unwrap().snapshot();
        let mut frame = json!({"id":id,"mode":settings.mode,"referrer":settings.referrer,"referrerPolicy":settings.policy,"cache":settings.cache,"credentials":settings.credentials,"method":settings.method,"url":url,"headers":fields,"redirect":settings.redirect,"integrity":integrity,"keepalive":settings.keepalive});
        let mut size = frame.to_string().len();
        if size > 131072 {
            complete(id, Err(failed()), cx)?;
            return Ok(promise);
        }
        if !req.body.is_null() {
            let Ok(encoded) = body::upload(&req.body, cx) else {
                complete(id, Err(failed()), cx)?;
                return Ok(promise);
            };
            size += encoded.len() + 13;
            frame["body"] = Value::String(encoded);
        }
        // The same IPC frame also carries the DOM snapshot.
        let state = registry(cx);
        if size + state.outgoing.iter().map(|(n, _)| n).sum::<usize>() <= 5_500_000 {
            state.outgoing.push((size, frame));
        } else {
            complete(id, Err(failed()), cx)?;
        }
    } else {
        complete(id, Err(failed()), cx)?;
    }
    Ok(promise)
}

fn data_response(url: &str, head: bool) -> Option<Received> {
    let data = data_url::DataUrl::process(url).ok()?;
    let mime = data.mime_type().to_string();
    let (bytes, _) = data.decode_to_vec().ok()?;
    Some(Received {
        kind: "basic",
        url: url.to_owned(),
        redirected: false,
        status: 200,
        text: "OK".into(),
        fields: vec![("content-type".into(), mime)],
        bytes: (!head).then_some(bytes),
    })
}

fn complete(id: u64, result: JsResult<Received>, cx: &mut Context) -> JsResult<()> {
    let Some(p) = registry(cx).pending.remove(&id) else {
        return Ok(());
    };
    abort::remove_algorithm(&p.signal, &p.hook);
    let (func, value) = match result.and_then(|r| r.build(None, &p.signal, cx)) {
        Ok(value) => (p.functions.resolve, value),
        Err(e) => (p.functions.reject, e.into_opaque(cx)?),
    };
    func.call(&JsValue::undefined(), &[value], cx)?;
    Ok(())
}

pub(crate) fn outgoing(cx: &mut Context) -> Vec<Value> {
    std::mem::take(&mut registry(cx).outgoing)
        .into_iter()
        .map(|(_, v)| v)
        .collect()
}

fn decode(frame: &Value) -> Option<Received> {
    Some(Received {
        kind: match frame["type"].as_str()? {
            "opaque" => "opaque",
            "opaqueredirect" => "opaqueredirect",
            "cors" => "cors",
            "basic" => "basic",
            _ => return None,
        },
        url: frame["url"].as_str()?.to_owned(),
        redirected: frame["redirected"].as_bool()?,
        status: u16::try_from(frame["status"].as_u64()?).ok()?,
        text: frame["statusText"].as_str()?.into(),
        fields: serde_json::from_value(frame["headers"].clone()).ok()?,
        bytes: match frame["body"].as_str() {
            Some(raw) => Some(BASE64_STANDARD.decode(raw).ok()?),
            None => None,
        },
    })
}
pub(crate) fn forget(id: u64, cx: &mut Context) {
    registry(cx).transfers.remove(&id);
}

fn headers(id: u64, frame: &Value, cx: &mut Context) -> JsResult<()> {
    let Some(p) = registry(cx).pending.remove(&id) else {
        return Ok(());
    };
    abort::remove_algorithm(&p.signal, &p.hook);
    let build = |cx: &mut Context| -> JsResult<(JsValue, JsValue)> {
        let info = decode(frame).ok_or_else(failed)?;
        let stream = network::create(id, &p.signal, cx)?;
        let value = info.build(Some(stream.clone()), &p.signal, cx)?;
        Ok((value, stream))
    };
    match build(cx) {
        Ok((response, stream)) => {
            // Register first: resolving a promise can synchronously invoke
            // an inherited then getter, which can cancel this very request.
            registry(cx).transfers.insert(id, stream);
            p.functions
                .resolve
                .call(&JsValue::undefined(), &[response], cx)?;
        }
        Err(e) => {
            let reason = e.into_opaque(cx)?;
            p.functions
                .reject
                .call(&JsValue::undefined(), &[reason], cx)?;
        }
    }
    Ok(())
}
pub(crate) fn receive(data: &Value, cx: &mut Context) -> JsResult<()> {
    if let Some(enabled) = data["networkEnabled"].as_bool() {
        registry(cx).network = enabled;
    }
    let frame = &data["fetchResult"];
    let Some(id) = frame["id"].as_u64() else {
        return Ok(());
    };
    if let Some(mut resource) = registry(cx).resources.remove(&id) {
        if resource.receive(frame) {
            registry(cx).resources.insert(id, resource);
        } else {
            match resource.kind {
                ResourceKind::Image(generation) => crate::events::dom::pictures::finish(
                    &resource.element,
                    generation,
                    &resource.url,
                    resource.body.as_deref(),
                    cx,
                )?,
                ResourceKind::Font => {
                    crate::events::dom::fonts::finish(&resource.element, resource.body, cx)?
                }
            }
        }
    } else if let Some(stream) = registry(cx).transfers.get(&id).cloned() {
        let result = if let Some(chunk) = frame["chunk"].as_str() {
            match BASE64_STANDARD.decode(chunk) {
                Ok(bytes) => network::push(&stream, &bytes, cx),
                Err(_) => Err(failed()),
            }
        } else {
            forget(id, cx);
            if frame["done"] == true {
                network::finish(&stream, cx)
            } else {
                Err(failed())
            }
        };
        if let Err(e) = result {
            forget(id, cx);
            network::error(&stream, e.into_opaque(cx)?, cx)?;
        }
    } else if registry(cx).pending.contains_key(&id) {
        if frame["stream"] == true {
            headers(id, frame, cx)?
        } else {
            complete(id, decode(frame).ok_or_else(failed), cx)?
        }
    }
    Ok(())
}

pub(crate) fn active(cx: &mut Context) -> Vec<u64> {
    let state = registry(cx);
    state
        .pending
        .keys()
        .chain(state.transfers.keys())
        .chain(state.resources.keys())
        .copied()
        .collect()
}

pub(crate) fn needs_dispatch(cx: &Context) -> bool {
    cx.get_data::<Registry>()
        .is_some_and(|r| !r.outgoing.is_empty())
}

impl Registry {
    fn full(&self) -> bool {
        self.pending.len() + self.transfers.len() + self.resources.len() >= 32
    }
}
// Keep font and image requests under the same connection and frame limits as fetch().
// Only the host can authorize the first hop and every subsequent redirect.
pub(crate) fn request_image(
    element: &JsObject,
    generation: u64,
    url: &str,
    cx: &mut Context,
) -> bool {
    request_resource(element, ResourceKind::Image(generation), url, cx)
}
pub(crate) fn request_font(element: &JsObject, url: &str, cx: &mut Context) -> bool {
    request_resource(element, ResourceKind::Font, url, cx)
}
fn request_resource(element: &JsObject, kind: ResourceKind, url: &str, cx: &mut Context) -> bool {
    let state = registry(cx);
    if !state.network || state.full() || url.len() > 65536 {
        return false;
    }
    state.serial += 1;
    let id = state.serial;
    let frame = json!({"id":id,"method":"GET","url":url.split('#').next().unwrap(),"mode":"same-origin","headers":[],"redirect":"follow","integrity":""});
    let size = frame.to_string().len();
    if size + state.outgoing.iter().map(|(n, _)| n).sum::<usize>() > 5_500_000 {
        return false;
    }
    state.outgoing.push((size, frame));
    state.resources.insert(
        id,
        Resource {
            element: element.clone(),
            kind,
            url: url.into(),
            body: None,
        },
    );
    true
}
pub(crate) fn cancel_image(element: &JsObject, cx: &mut Context) {
    let state = registry(cx);
    if let Some(id) = state
        .resources
        .iter()
        .find_map(|(&id, p)| (&p.element == element).then_some(id))
    {
        state.resources.remove(&id);
        state.outgoing.retain(|(_, r)| r["id"] != id);
    }
}
impl Resource {
    // Until a valid header frame arrives there is no readable response.
    fn receive(&mut self, frame: &Value) -> bool {
        if frame["stream"] == true && frame["type"] == "basic" && self.body.is_none() {
            if matches!(self.kind, ResourceKind::Font)
                && !frame["status"]
                    .as_u64()
                    .is_some_and(|n| (200..300).contains(&n))
            {
                return false;
            }
            self.body = Some(Vec::new());
            return true;
        }
        if let Some(body) = self.body.as_mut() {
            if frame["done"] == true {
                return false;
            }
            if let Some(s) = frame["chunk"].as_str()
                && let Ok(chunk) = BASE64_STANDARD.decode(s)
                && body.len() + chunk.len() <= 4_000_000
            {
                body.extend_from_slice(&chunk);
                return true;
            }
        }
        self.body = None;
        false
    }
}
