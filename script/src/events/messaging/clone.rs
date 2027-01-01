// Subset of Blink PostMessageHelper, SerializedScriptValue and the V8
// serializer. Preserve aliases and cycles. No IPC payload or filesystem I/O.
use super::*;
use boa_engine::{
    builtins::{object::OrdinaryObject, typed_array::TypedArrayKind},
    object::builtins::{JsArray, JsArrayBuffer, JsDataView, JsDate, JsTypedArray},
    property::PropertyKey,
};
use std::collections::HashMap;

pub(super) fn list(value: &JsValue, sequence: bool, cx: &mut Context) -> JsResult<Vec<JsObject>> {
    if value.is_null_or_undefined() {
        return Ok(vec![]);
    }
    let options = value
        .as_object()
        .ok_or_else(|| invalid("Expected transfer list or options"))?;
    let mut input = value.clone();
    let mut method = if sequence {
        options.get(JsSymbol::iterator(), cx)?
    } else {
        JsValue::undefined()
    };
    if method.is_null_or_undefined() {
        input = options.get(js_string!("transfer"), cx)?;
        if input.is_undefined() {
            return Ok(vec![]);
        }
        method = input
            .as_object()
            .ok_or_else(crate::sequence::iter_error)?
            .get(JsSymbol::iterator(), cx)?;
    }
    crate::sequence::sequence(&input, &method, cx, |v, _| {
        v.as_object()
            .ok_or_else(|| invalid("Expected transferable object"))
    })
}

fn failed<T>(cx: &mut Context) -> JsResult<T> {
    Err(event::exception("DataCloneError", cx)?)
}

#[derive(Default)]
struct Graph {
    copies: HashMap<JsObject, JsObject>,
    pending: Vec<(JsObject, JsObject, PropertyKey)>,
}

impl Graph {
    fn value(&mut self, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
        if v.is_symbol() || v.is_callable() {
            return failed(cx);
        }
        let Some(source) = v.as_object() else {
            return Ok(v.clone());
        };
        if let Some(copy) = self.copies.get(&source) {
            return Ok(copy.clone().into());
        }
        let copy: JsObject = if let Some(blob) = crate::blob::clone_object(&source, cx)? {
            blob
        } else if let Ok(buf) = JsArrayBuffer::from_object(source.clone()) {
            let Some(raw) = buf.data() else {
                return failed(cx);
            };
            let out = JsArrayBuffer::new(raw.len(), cx)?;
            out.data_mut().unwrap().copy_from_slice(&raw);
            out.into()
        } else if let Ok(view) = JsTypedArray::from_object(source.clone()) {
            use TypedArrayKind::*;
            let c = cx.intrinsics().constructors();
            let constructor = match view.kind().unwrap() {
                Int8 => c.typed_int8_array(),
                Uint8 => c.typed_uint8_array(),
                Uint8Clamped => c.typed_uint8clamped_array(),
                Int16 => c.typed_int16_array(),
                Uint16 => c.typed_uint16_array(),
                Int32 => c.typed_int32_array(),
                Uint32 => c.typed_uint32_array(),
                Float16 => c.typed_float16_array(),
                Float32 => c.typed_float32_array(),
                Float64 => c.typed_float64_array(),
                BigInt64 => c.typed_bigint64_array(),
                BigUint64 => c.typed_biguint64_array(),
            }
            .constructor();
            let buffer = self.value(&view.buffer(cx)?, cx)?;
            constructor.construct(
                &[
                    buffer,
                    view.byte_offset(cx)?.into(),
                    view.length(cx)?.into(),
                ],
                None,
                cx,
            )?
        } else if let Ok(view) = JsDataView::from_object(source.clone()) {
            let buffer = self.value(&view.buffer(cx)?, cx)?;
            let ctor = cx.intrinsics().constructors().data_view().constructor();
            ctor.construct(
                &[
                    buffer,
                    view.byte_offset(cx)?.into(),
                    view.byte_length(cx)?.into(),
                ],
                None,
                cx,
            )?
        } else if let Ok(date) = JsDate::from_object(source.clone()) {
            let copy = JsDate::new(cx);
            copy.set_time(date.get_time(cx)?, cx)?;
            copy.into()
        } else if source.is_ordinary() || source.is_array() {
            let dest: JsObject = if source.is_array() {
                let arr = JsArray::new(cx)?;
                arr.set(
                    js_string!("length"),
                    source.get(js_string!("length"), cx)?,
                    true,
                    cx,
                )?;
                arr.into()
            } else {
                JsObject::with_object_proto(cx.intrinsics())
            };
            for key in source.own_property_keys(cx)?.into_iter().rev() {
                if !matches!(key, PropertyKey::Symbol(_))
                    && OrdinaryObject::property_is_enumerable(v, &[key.clone().into()], cx)?
                        .to_boolean()
                {
                    self.pending.push((source.clone(), dest.clone(), key));
                }
            }
            dest
        } else {
            return failed(cx);
        };
        self.copies.insert(source, copy.clone());
        Ok(copy.into())
    }
}

pub(super) fn serialize(
    input: &JsValue,
    transfer: Vec<JsObject>,
    sender: Option<&JsObject>,
    cx: &mut Context,
) -> JsResult<Message> {
    let mut graph = Graph::default();
    let mut ports = Vec::new();
    let mut buffers = Vec::new();
    for obj in transfer {
        if obj.is::<Port>() {
            if sender == Some(&obj)
                || obj.downcast_ref::<Port>().unwrap().detached
                || graph.copies.contains_key(&obj)
            {
                return failed(cx);
            }
            let fresh = Port::create(cx)?;
            graph.copies.insert(obj.clone(), fresh.clone());
            ports.push((obj, fresh));
        } else if let Ok(buffer) = JsArrayBuffer::from_object(obj.clone()) {
            if buffer.data().is_none() || buffers.iter().any(|(o, _)| o == &obj) {
                return failed(cx);
            }
            buffers.push((obj, buffer));
        } else {
            return failed(cx);
        }
    }
    let value = graph.value(input, cx)?;
    while let Some((source, dest, key)) = graph.pending.pop() {
        if source.has_own_property(key.clone(), cx)? {
            let copy = graph.value(&source.get(key.clone(), cx)?, cx)?;
            dest.create_data_property_or_throw(key, copy, cx)?;
        }
    }
    // User getters can reenter the serializer. Revalidate every transferable
    // before changing any endpoint or detaching any backing store.
    if buffers.iter().any(|(_, b)| b.data().is_none())
        || ports
            .iter()
            .any(|(p, _)| p.downcast_ref::<Port>().unwrap().detached)
    {
        return failed(cx);
    }
    // Ordinary clones snapshot when visited. Transfers move their final
    // contents after all getters run, even if the buffer was visited first.
    for (old, buffer) in &buffers {
        if let Some(dest) = graph.copies.get(old) {
            let copy = JsArrayBuffer::from_object(dest.clone())?;
            if copy.byte_length() != buffer.byte_length() {
                return failed(cx);
            }
            copy.data_mut()
                .unwrap()
                .copy_from_slice(&buffer.data().unwrap());
        }
    }
    for (_, b) in buffers {
        b.detach(&JsValue::undefined())?;
    }
    let mut moved = vec![];
    for (old, new) in ports {
        let mut original = old.downcast_mut::<Port>().unwrap();
        original.detached = true;
        let mut dest = new.downcast_mut::<Port>().unwrap();
        dest.queue = std::mem::take(&mut original.queue);
        dest.closed = original.closed;
        dest.peer = original.peer.take();
        if let Some(peer) = &dest.peer {
            peer.downcast_mut::<Port>().unwrap().peer = Some(new.clone());
        }
        drop(dest);
        moved.push(new);
    }
    Ok(Message {
        value,
        ports: moved,
    })
}
