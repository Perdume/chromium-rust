// Live Web IDL pair iterables. Each interface has a distinct iterator prototype
// and brand. Release the list borrow before invoking a forEach callback.
use boa_engine::{
    Context, JsArgs, JsData, JsNativeError, JsResult, JsString, JsSymbol, JsValue, NativeFunction,
    builtins::iterable::create_iter_result_object,
    class::Class,
    js_string,
    object::{FunctionObjectBuilder, JsObject, builtins::JsArray},
    property::PropertyDescriptor,
};
use boa_gc::{Finalize, Trace};
use std::marker::PhantomData;

fn receiver() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid pair iterator receiver")
}

struct IteratorPrototype<T>(JsObject, PhantomData<T>);

pub trait PairIterable: Class {
    const ITERATOR: &'static str = "entries";
    fn at(&self, index: usize) -> Option<(JsValue, JsValue)>;
    fn iterate(
        action: &str,
        obj: JsObject,
        this: &JsValue,
        args: &[JsValue],
        cx: &mut Context,
    ) -> JsResult<JsValue> {
        if action == "forEach" {
            let callback = args
                .get_or_undefined(0)
                .as_callable()
                .ok_or_else(|| JsNativeError::typ().with_message("Expected callable"))?;
            let mut index = 0;
            loop {
                let Some((key, value)) = obj.downcast_ref::<Self>().unwrap().at(index) else {
                    break;
                };
                callback.call(args.get_or_undefined(1), &[value, key, this.clone()], cx)?;
                index += 1;
            }
            return Ok(JsValue::undefined());
        }
        {
            let proto = cx.get_data::<IteratorPrototype<Self>>().unwrap().0.clone();
            let mode = match action {
                "keys" => Mode::Keys,
                "values" => Mode::Values,
                _ => Mode::Entries,
            };
            Ok(JsObject::from_proto_and_data(
                proto,
                Cursor::<Self> {
                    brand: PhantomData,
                    list: Some(obj),
                    index: 0,
                    mode,
                },
            )
            .into())
        }
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Keys,
    Values,
    Entries,
}

#[derive(JsData, Trace, Finalize)]
struct Cursor<T: PairIterable> {
    list: Option<JsObject>,
    index: usize,
    #[unsafe_ignore_trace]
    mode: Mode,
    #[unsafe_ignore_trace]
    brand: PhantomData<T>,
}

impl<T: PairIterable> Cursor<T> {
    fn next(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object().ok_or_else(receiver)?;
        let mut state = object.downcast_mut::<Self>().ok_or_else(receiver)?;
        let Some((key, value)) = state
            .list
            .as_ref()
            .and_then(|list| list.downcast_ref::<T>()?.at(state.index))
        else {
            state.list = None;
            return Ok(create_iter_result_object(JsValue::undefined(), true, cx));
        };
        state.index += 1;
        let value = match state.mode {
            Mode::Keys => key,
            Mode::Values => value,
            Mode::Entries => JsArray::from_iter([key, value], cx).into(),
        };
        Ok(create_iter_result_object(value, false, cx))
    }
}

pub fn register<T: PairIterable>(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<T>()?;
    let proto = cx.get_global_class::<T>().unwrap().prototype();
    let entries = proto.get(JsString::from(T::ITERATOR), cx)?;
    proto.define_property_or_throw(
        JsSymbol::iterator(),
        PropertyDescriptor::builder()
            .value(entries)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    let iterator = JsObject::with_object_proto(cx.intrinsics());
    iterator.set_prototype(Some(cx.intrinsics().constructors().iterator().prototype()));
    let next =
        FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(Cursor::<T>::next))
            .name(js_string!("next"))
            .build();
    iterator.define_property_or_throw(
        js_string!("next"),
        PropertyDescriptor::builder()
            .value(next)
            .enumerable(true)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    iterator.define_property_or_throw(
        JsSymbol::to_string_tag(),
        PropertyDescriptor::builder()
            .value(JsString::from(format!("{} Iterator", T::NAME)))
            .configurable(true),
        cx,
    )?;
    cx.insert_data(IteratorPrototype::<T>(iterator, PhantomData));
    Ok(())
}
