// Web IDL legacy platform objects. Keep the backing object private so
// getters can validate receivers without reading user-defined properties.
use super::*;
use boa_engine::{
    object::builtins::{JsArray, JsProxy, JsWeakMap},
    property::PropertyKey,
};

pub(super) trait Indexed: JsData + Trace + 'static {
    fn index(target: &JsObject, i: usize, _: &mut Context) -> Option<JsValue>;
    fn writable_index(_target: &JsObject) -> bool {
        false
    }
    fn put(_target: &JsObject, _i: usize, _value: &JsValue, _cx: &mut Context) -> JsResult<bool> {
        Ok(false)
    }
    // Named string-valued properties (CSSStyleDeclaration). Expandos
    // defined on the wrapper take precedence over the virtual properties.
    fn property(_key: &JsString, _cx: &Context) -> Option<String> {
        None
    }
    fn read_property(_target: &JsObject, _name: &str, _cx: &mut Context) -> JsResult<JsValue> {
        Ok(JsValue::undefined())
    }
    fn write_property(
        _target: &JsObject,
        _name: &str,
        _value: &JsValue,
        _cx: &mut Context,
    ) -> JsResult<bool> {
        Ok(false)
    }
    fn enumerate(target: &JsObject, _cx: &mut Context) -> JsResult<(usize, Vec<JsString>)> {
        Ok(Self::keys(target))
    }
    fn keys(target: &JsObject) -> (usize, Vec<JsString>);
    fn named(_target: &JsObject, _key: &JsString, _: &mut Context) -> Option<JsObject> {
        None
    }
}

struct Bindings {
    targets: JsWeakMap,
    get: JsObject,
    set: JsObject,
    define: JsObject,
    delete: JsObject,
}

pub(super) fn target<T: Indexed>(v: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let key = v
        .as_object()
        .ok_or_else(|| invalid("Invalid collection receiver"))?;
    let targets = cx.get_data::<Bindings>().unwrap().targets.clone();
    targets
        .get(&key, cx)?
        .as_object()
        .filter(|t| t.is::<T>())
        .ok_or_else(|| invalid("Invalid collection receiver"))
}

// Indexed properties precede the prototype. A supported name only becomes
// visible if neither an expando nor a prototype already supplies the key.
fn lookup<T: Indexed>(args: &[JsValue], cx: &mut Context) -> JsResult<Option<(JsValue, bool)>> {
    let target = args[0].as_object().unwrap();
    match args[1].to_property_key(cx)? {
        PropertyKey::Index(i) => Ok(T::index(&target, i.get() as usize, cx).map(|v| (v, true))),
        PropertyKey::String(key) if !key.is_empty() && !target.has_property(key.clone(), cx)? => {
            Ok(T::named(&target, &key, cx).map(|v| (v.into(), false)))
        }
        _ => Ok(None),
    }
}

fn property<T: Indexed>(
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<Option<(JsObject, String)>> {
    let Some(key) = args[1].as_string() else {
        return Ok(None);
    };
    let Some(name) = T::property(&key, cx) else {
        return Ok(None);
    };
    let target = args[0].as_object().unwrap();
    Ok((!target.has_own_property(key, cx)?).then_some((target, name)))
}

fn protected<T: Indexed>(args: &[JsValue], cx: &mut Context) -> JsResult<bool> {
    Ok(
        matches!(args[1].to_property_key(cx)?, PropertyKey::Index(_))
            || lookup::<T>(args, cx)?.is_some(),
    )
}

pub(super) fn wrap<T: Indexed>(target: JsObject, cx: &mut Context) -> JsResult<JsObject> {
    debug_assert!(target.is::<T>());
    let list: JsObject = JsProxy::builder(target.clone())
        .get(|_, args, cx| {
            if let Some((target, name)) = property::<T>(args, cx)? {
                return T::read_property(&target, &name, cx);
            }
            if let Some((value, _)) = lookup::<T>(args, cx)? {
                return Ok(value);
            }
            let f = cx.get_data::<Bindings>().unwrap().get.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .has(|_, args, cx| {
            if property::<T>(args, cx)?.is_some() || lookup::<T>(args, cx)?.is_some() {
                return Ok(true.into());
            }
            args[0]
                .as_object()
                .unwrap()
                .has_property(args[1].to_property_key(cx)?, cx)
                .map(Into::into)
        })
        .get_own_property_descriptor(|_, args, cx| {
            if let Some((value, enumerable)) = lookup::<T>(args, cx)? {
                return Ok(ObjectInitializer::new(cx)
                    .property(js_string!("value"), value, Attribute::all())
                    .property(
                        js_string!("writable"),
                        enumerable && T::writable_index(&args[0].as_object().unwrap()),
                        Attribute::all(),
                    )
                    .property(js_string!("configurable"), true, Attribute::all())
                    .property(js_string!("enumerable"), enumerable, Attribute::all())
                    .build()
                    .into());
            }
            boa_engine::builtins::object::OrdinaryObject::get_own_property_descriptor(
                &JsValue::undefined(),
                args,
                cx,
            )
        })
        .set(|_, args, cx| {
            if let Some((target, name)) = property::<T>(args, cx)? {
                return T::write_property(&target, &name, &args[2], cx).map(Into::into);
            }
            if let PropertyKey::Index(i) = args[1].to_property_key(cx)? {
                return T::put(
                    &args[0].as_object().unwrap(),
                    i.get() as usize,
                    &args[2],
                    cx,
                )
                .map(Into::into);
            }
            if protected::<T>(args, cx)? {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().set.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .define_property(|_, args, cx| {
            if protected::<T>(args, cx)? {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().define.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .delete_property(|_, args, cx| {
            if lookup::<T>(args, cx)?.is_some() {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().delete.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .prevent_extensions(|_, _, _| Ok(false.into()))
        .own_keys(|_, args, cx| {
            let target = args[0].as_object().unwrap();
            let (len, names) = T::enumerate(&target, cx)?;
            let mut keys: Vec<JsValue> = (0..len)
                .map(|i| JsString::from(i.to_string()).into())
                .collect();
            for name in names {
                if let PropertyKey::String(key) = PropertyKey::from(name)
                    && !target.has_property(key.clone(), cx)?
                {
                    keys.push(key.into());
                }
            }
            keys.extend(target.own_property_keys(cx)?.into_iter().map(JsValue::from));
            Ok(JsArray::from_iter(keys, cx).into())
        })
        .build(cx)?
        .into();
    let targets = cx.get_data::<Bindings>().unwrap().targets.clone();
    targets.set(&list, target.into(), cx)?;
    Ok(list)
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    let reflect = cx
        .global_object()
        .get(js_string!("Reflect"), cx)?
        .as_object()
        .unwrap();
    let mut method = |key: &str| -> JsResult<JsObject> {
        Ok(reflect.get(JsString::from(key), cx)?.as_callable().unwrap())
    };
    let bindings = Bindings {
        get: method("get")?,
        set: method("set")?,
        define: method("defineProperty")?,
        delete: method("deleteProperty")?,
        targets: JsWeakMap::new(cx),
    };
    cx.insert_data(bindings);
    Ok(())
}
