// Subset of Blink PostMessageHelper, SerializedScriptValue and the V8
// serializer. Preserve aliases and cycles. No IPC payload or filesystem I/O.
use super::*;
use crate::events::dom::canvas::offscreen;
use boa_engine::{
    JsBigInt,
    builtins::{
        dataview::DataView, error::Error, map::ordered_map::OrderedMap, object::OrdinaryObject,
        regexp::RegExp, set::ordered_set::OrderedSet, typed_array::TypedArray,
    },
    object::builtins::{
        JsArray, JsArrayBuffer, JsDataView, JsDate, JsMap, JsRegExp, JsSet, JsTypedArray,
    },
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

// Keep work iterative. Both ordinary properties and Error.cause can
// refer back to an object already seen or form arbitrarily long chains.
enum Pending {
    Property(JsObject, JsObject, PropertyKey),
    Cause(JsObject, JsValue),
    MapKey(JsMap, JsValue, JsValue),
    MapValue(JsMap, JsValue, JsValue),
    SetValue(JsSet, JsValue),
}

fn boxed(o: &JsObject) -> Option<JsValue> {
    if let Some(v) = o.downcast_ref::<bool>() {
        return Some((*v).into());
    }
    if let Some(v) = o.downcast_ref::<JsString>() {
        return Some(v.clone().into());
    }
    if let Some(v) = o.downcast_ref::<f64>() {
        return Some((*v).into());
    }
    o.downcast_ref::<JsBigInt>().map(|v| v.clone().into())
}

fn define_hidden(obj: &JsObject, key: JsString, value: JsValue, cx: &mut Context) -> JsResult<()> {
    obj.define_property_or_throw(
        key,
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .enumerable(false)
            .configurable(true),
        cx,
    )?;
    Ok(())
}

#[derive(Default)]
struct Graph {
    copies: HashMap<JsObject, JsObject>,
    pending: Vec<Pending>,
}

impl Graph {
    // V8 WriteJSError snapshots own data descriptors before reading name
    // and stack. Copying cause last permits cycles through the new Error.
    fn error(&mut self, source: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
        let data = |key: JsString| {
            source
                .borrow()
                .properties()
                .get(&key.into())
                .and_then(|d| d.value().cloned())
        };
        let message = data(js_string!("message"));
        let cause = data(js_string!("cause"));
        let name = source.get(js_string!("name"), cx)?.to_string(cx)?;
        let ctors = cx.intrinsics().constructors();
        let ctor = match name.to_std_string_lossy().as_str() {
            "EvalError" => ctors.eval_error(),
            "RangeError" => ctors.range_error(),
            "ReferenceError" => ctors.reference_error(),
            "SyntaxError" => ctors.syntax_error(),
            "TypeError" => ctors.type_error(),
            "URIError" => ctors.uri_error(),
            _ => ctors.error(),
        }
        .constructor();
        let message = message
            .map(|m| m.to_string(cx).map(JsValue::from))
            .transpose()?;
        let stack = source.get(js_string!("stack"), cx)?;
        let copy = ctor.construct(message.as_slice(), None, cx)?;
        define_hidden(
            &copy,
            js_string!("stack"),
            if stack.is_string() {
                stack
            } else {
                JsValue::undefined()
            },
            cx,
        )?;
        if let Some(value) = cause {
            self.pending.push(Pending::Cause(copy.clone(), value));
        }
        Ok(copy)
    }

    // Read internal slots rather than author-defined buffer/length getters.
    // A tracking view must be constructed without an explicit length.
    fn view(&mut self, source: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
        let (buffer, ctor, offset, length) =
            if let Ok(view) = JsTypedArray::from_object(source.clone()) {
                let buffer = view.buffer(cx)?;
                let Some(buf) = buffer
                    .as_object()
                    .and_then(|o| JsArrayBuffer::from_object(o).ok())
                else {
                    return failed(cx);
                };
                let ta = source.downcast_ref::<TypedArray>().unwrap();
                if ta.is_out_of_bounds(buf.byte_length()) {
                    return failed(cx);
                }
                let len = if ta.is_auto_length() {
                    None
                } else {
                    Some(view.length(cx)?)
                };
                (
                    buffer,
                    crate::blob::typed_constructor(view.kind().unwrap(), cx),
                    view.byte_offset(cx)?,
                    len,
                )
            } else {
                let view = JsDataView::from_object(source.clone())?;
                let buffer = view.buffer(cx)?;
                let Some(buf) = buffer
                    .as_object()
                    .and_then(|o| JsArrayBuffer::from_object(o).ok())
                else {
                    return failed(cx);
                };
                let data = source.downcast_ref::<DataView>().unwrap();
                if data.is_out_of_bounds(buf.byte_length()) {
                    return failed(cx);
                }
                let len = if data.is_auto_length() {
                    None
                } else {
                    Some(view.byte_length(cx)? as usize)
                };
                (
                    buffer,
                    cx.intrinsics().constructors().data_view().constructor(),
                    view.byte_offset(cx)? as usize,
                    len,
                )
            };
        let copy = self.value(&buffer, cx)?;
        let args = [
            copy,
            offset.into(),
            length.map_or_else(JsValue::undefined, JsValue::from),
        ];
        let n = if length.is_some() { 3 } else { 2 };
        match ctor.construct(&args[..n], None, cx) {
            Ok(view) => Ok(view),
            Err(_) => failed(cx),
        }
    }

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
        let copy: JsObject = if let Some(image) = bitmap::clone_object(&source, cx)? {
            image
        } else if let Some(blob) = crate::blob::clone_object(&source, cx)? {
            blob
        } else if let Ok(buf) = JsArrayBuffer::from_object(source.clone()) {
            let Some(raw) = buf.data() else {
                return failed(cx);
            };
            let mut out = JsArrayBuffer::new(raw.len(), cx)?;
            if let Some(maximum) = buf.borrow().data().maximum() {
                out = out.with_max_byte_length(maximum);
            }
            out.data_mut().unwrap().copy_from_slice(&raw);
            out.into()
        } else if source.is::<TypedArray>() || source.is::<DataView>() {
            self.view(&source, cx)?
        } else if let Some(value) = boxed(&source) {
            value.to_object(cx)?
        } else if let Some(re) = source.downcast_ref::<RegExp>() {
            JsRegExp::new(
                re.original_source().clone(),
                re.original_flags().clone(),
                cx,
            )?
            .into()
        } else if let Some(map) = source.downcast_ref::<OrderedMap<JsValue>>() {
            // Snapshot the insertion order before getters on keys or values
            // can add or delete entries. The pending work list is LIFO.
            let dest = JsMap::new(cx);
            let start = self.pending.len();
            self.pending.extend(
                map.iter()
                    .map(|(k, v)| Pending::MapKey(dest.clone(), k.clone(), v.clone())),
            );
            self.pending[start..].reverse();
            dest.into()
        } else if let Some(set) = source.downcast_ref::<OrderedSet>() {
            let dest = JsSet::new(cx);
            let start = self.pending.len();
            self.pending.extend(
                set.iter()
                    .map(|v| Pending::SetValue(dest.clone(), v.clone())),
            );
            self.pending[start..].reverse();
            dest.into()
        } else if source.is::<Error>() {
            self.error(&source, cx)?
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
                    self.pending
                        .push(Pending::Property(source.clone(), dest.clone(), key));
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
    let mut bitmaps = Vec::new();
    let mut canvases = Vec::new();
    for obj in transfer {
        if let Some(image) = obj.downcast_ref::<bitmap::Bitmap>() {
            if image.0.is_none() || bitmaps.contains(&obj) {
                return failed(cx);
            }
            bitmaps.push(obj.clone());
        } else if offscreen::is_offscreen(&obj) {
            if graph.copies.contains_key(&obj) {
                return failed(cx);
            }
            let copy = offscreen::prepare(&obj, cx)?;
            graph.copies.insert(obj.clone(), copy.clone());
            canvases.push((obj, copy));
        } else if obj.is::<Port>() {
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
            if !buffer.borrow().data().is_transferable() || buffers.iter().any(|(o, _)| o == &obj) {
                return failed(cx);
            }
            buffers.push((obj, buffer));
        } else {
            return failed(cx);
        }
    }
    let value = graph.value(input, cx)?;
    while let Some(item) = graph.pending.pop() {
        match item {
            Pending::Property(source, dest, key) => {
                if source.has_own_property(key.clone(), cx)? {
                    let copy = graph.value(&source.get(key.clone(), cx)?, cx)?;
                    dest.create_data_property_or_throw(key, copy, cx)?;
                }
            }
            Pending::MapKey(map, key, value) => {
                // Fully visit the key before looking at the value.
                let pos = graph.pending.len();
                let key = graph.value(&key, cx)?;
                graph
                    .pending
                    .insert(pos, Pending::MapValue(map, key, value));
            }
            Pending::MapValue(map, key, value) => {
                map.set(key, graph.value(&value, cx)?, cx)?;
            }
            Pending::SetValue(set, value) => {
                set.add(graph.value(&value, cx)?, cx)?;
            }
            Pending::Cause(dest, value) => {
                let copy = graph.value(&value, cx)?;
                define_hidden(&dest, js_string!("cause"), copy, cx)?;
            }
        }
    }
    // User getters can reenter the serializer. Revalidate every transferable
    // before changing any endpoint or detaching any backing store.
    for (obj, _) in &canvases {
        offscreen::validate(obj, cx)?;
    }
    if bitmaps
        .iter()
        .any(|o| o.downcast_ref::<bitmap::Bitmap>().unwrap().0.is_none())
        || buffers
            .iter()
            .any(|(_, b)| !b.borrow().data().is_transferable())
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
                copy.borrow_mut()
                    .data_mut()
                    .resize(buffer.byte_length() as u64)?;
            }
            copy.data_mut()
                .unwrap()
                .copy_from_slice(&buffer.data().unwrap());
        }
    }
    for (_, b) in buffers {
        b.detach(&JsValue::undefined())?;
    }
    for (old, new) in canvases {
        offscreen::commit(&old, &new);
    }
    for old in bitmaps {
        old.downcast_mut::<bitmap::Bitmap>().unwrap().0 = None;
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
