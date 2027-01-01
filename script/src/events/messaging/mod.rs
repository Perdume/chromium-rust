// Blink core/messaging/message_channel.cc and message_port.cc. Channels
// here are local to a document. A transferred endpoint owns the pending
// messages but never inherits the original JavaScript listeners.
mod clone;
use super::*;
use boa_engine::JsSymbol;
use std::collections::VecDeque;

const GLOBAL: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);

#[derive(Trace, Finalize, JsData)]
struct Channel([JsObject; 2]);

#[derive(Trace, Finalize, JsData)]
pub(super) struct Port {
    pub data: JsObject,
    peer: Option<JsObject>,
    queue: VecDeque<Message>,
    started: bool,
    detached: bool,
    closed: bool,
}

#[derive(Trace, Finalize)]
struct Message {
    value: JsValue,
    ports: Vec<JsObject>,
}

impl Port {
    fn create(cx: &mut Context) -> JsResult<JsObject> {
        let data = Target::from_data(Target::default(), cx)?;
        Self::from_data(
            Self {
                data,
                peer: None,
                queue: VecDeque::new(),
                started: false,
                detached: false,
                closed: false,
            },
            cx,
        )
    }
}

fn port(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Port>())
        .ok_or_else(|| invalid("Expected MessagePort"))
}

impl Class for Channel {
    const NAME: &'static str = "MessageChannel";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let a = Port::create(cx)?;
        let b = Port::create(cx)?;
        a.downcast_mut::<Port>().unwrap().peer = Some(b.clone());
        b.downcast_mut::<Port>().unwrap().peer = Some(a.clone());
        Ok(Self([a, b]))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("MessageChannel"),
            Attribute::CONFIGURABLE,
        );
        for (i, key) in ["port1", "port2"].into_iter().enumerate() {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this
                        .as_object()
                        .ok_or_else(|| invalid("Expected MessageChannel"))?;
                    let channel = obj
                        .downcast_ref::<Channel>()
                        .ok_or_else(|| invalid("Expected MessageChannel"))?;
                    Ok(channel.0[i].clone().into())
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        Ok(())
    }
}

impl Class for Port {
    const NAME: &'static str = "MessagePort";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class
            .property(
                JsSymbol::to_string_tag(),
                js_string!("MessagePort"),
                Attribute::CONFIGURABLE,
            )
            .method(
                js_string!("postMessage"),
                1,
                NativeFunction::from_fn_ptr(post),
            )
            .method(
                js_string!("start"),
                0,
                NativeFunction::from_fn_ptr(|this, _, cx| {
                    start(port(this)?, cx);
                    Ok(JsValue::undefined())
                }),
            )
            .method(
                js_string!("close"),
                0,
                NativeFunction::from_fn_ptr(|this, _, _| {
                    let obj = port(this)?;
                    let mut endpoint = obj.downcast_mut::<Port>().unwrap();
                    endpoint.closed = true;
                    endpoint.queue.clear();
                    if let Some(peer) = endpoint.peer.take() {
                        peer.downcast_mut::<Port>().unwrap().peer = None;
                    }
                    Ok(JsValue::undefined())
                }),
            );
        Ok(())
    }
}

pub(super) fn start(obj: JsObject, cx: &mut Context) {
    let count = {
        let mut endpoint = obj.downcast_mut::<Port>().unwrap();
        if endpoint.started || endpoint.closed || endpoint.detached {
            return;
        }
        endpoint.started = true;
        endpoint.queue.len()
    };
    for _ in 0..count {
        schedule(obj.clone(), cx);
    }
}

fn schedule(obj: JsObject, cx: &mut Context) {
    crate::timers::queue_task(cx, move |cx| {
        let next = obj.downcast_mut::<Port>().unwrap().queue.pop_front();
        if let Some(message) = next {
            let event = payload::message(message.value.clone(), &message.ports, cx)?;
            dispatch(&obj, &obj, &event, true, None, cx)?;
        }
        Ok(JsValue::undefined())
    });
}

fn post(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = port(this)?;
    let value = required(args, 0)?;
    let transfer = clone::list(args.get_or_undefined(1), true, cx)?;
    if obj.downcast_ref::<Port>().unwrap().peer.is_none() {
        return Ok(JsValue::undefined());
    }
    let message = clone::serialize(value, transfer, Some(&obj), cx)?;
    let peer = obj.downcast_ref::<Port>().unwrap().peer.clone();
    if let Some(peer) = peer {
        let started = {
            let mut endpoint = peer.downcast_mut::<Port>().unwrap();
            endpoint.queue.push_back(message);
            endpoint.started
        };
        if started {
            schedule(peer, cx);
        }
    }
    Ok(JsValue::undefined())
}

pub(crate) fn copy_chunk(value: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    Ok(clone::serialize(value, vec![], None, cx)?.value.clone())
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Channel>()?;
    cx.register_global_class::<Port>()?;
    let port = cx.get_global_class::<Port>().unwrap();
    let base = cx.get_global_class::<Target>().unwrap();
    port.constructor().set_prototype(Some(base.constructor()));
    let prototype = port.prototype();
    prototype.set_prototype(Some(base.prototype()));
    handler(&prototype, "message", cx)?;
    handler(&prototype, "messageerror", cx)?;
    cx.register_global_builtin_callable(
        js_string!("structuredClone"),
        1,
        NativeFunction::from_fn_ptr(|_, args, cx| {
            let value = required(args, 0)?;
            let transfer = clone::list(args.get_or_undefined(1), false, cx)?;
            Ok(clone::serialize(value, transfer, None, cx)?.value.clone())
        }),
    )
}
