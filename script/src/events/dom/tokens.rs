// Blink DOMTokenList and SpaceSplitString. See upstream/NOTICES and LGPL-2.1.
use super::*;
use boa_engine::{
    JsSymbol,
    object::builtins::{JsArray, JsProxy, JsWeakMap},
    property::PropertyKey,
};
use std::collections::HashSet;

fn space(c: u16) -> bool {
    matches!(c, 9 | 10 | 12 | 13 | 32)
}

// Split DOMStrings on the five HTML spaces only. Keep the UTF-16 code
// units (including unpaired surrogates), order, and first occurrence.
pub(super) fn split(value: &JsString, fold: bool) -> Vec<JsString> {
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    let mut start = 0;
    for (end, unit) in value.iter().chain(std::iter::once(32)).enumerate() {
        if !space(unit) {
            continue;
        }
        if start < end {
            let mut token = value.slice(start, end);
            if fold {
                let units: Vec<u16> = token
                    .iter()
                    .map(|u| if (65..=90).contains(&u) { u + 32 } else { u })
                    .collect();
                token = JsString::from(units.as_slice());
            }
            if seen.insert(token.clone()) {
                words.push(token);
            }
        }
        start = end + 1;
    }
    words
}

fn serialize(words: &[JsString]) -> JsString {
    let mut units = Vec::new();
    for word in words {
        if !units.is_empty() {
            units.push(32);
        }
        units.extend(word.iter());
    }
    JsString::from(units.as_slice())
}

#[derive(Trace, Finalize, JsData)]
struct Tokens {
    element: JsObject,
    source: Option<JsString>,
    words: Vec<JsString>,
}

// Never keep a borrow across user-defined argument conversions or getters.
fn items<T>(target: &JsObject, read: impl FnOnce(&[JsString]) -> T) -> T {
    let mut list = target.downcast_mut::<Tokens>().unwrap();
    let now = attr(&list.element, "class");
    if list.source != now {
        list.words = now.as_ref().map(|s| split(s, false)).unwrap_or_default();
        list.source = now;
    }
    read(&list.words)
}

struct Bindings {
    targets: JsWeakMap,
    get: JsObject,
    set: JsObject,
    define: JsObject,
    delete: JsObject,
}

fn target(v: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let key = v
        .as_object()
        .ok_or_else(|| invalid("Expected DOMTokenList"))?;
    let targets = cx.get_data::<Bindings>().unwrap().targets.clone();
    targets
        .get(&key, cx)?
        .as_object()
        .ok_or_else(|| invalid("Expected DOMTokenList"))
}

fn element_of(v: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    Ok(target(v, cx)?
        .downcast_ref::<Tokens>()
        .unwrap()
        .element
        .clone())
}

fn replace(list: &mut Vec<JsString>, old: &JsString, new: &JsString) -> bool {
    let Some(index) = list.iter().position(|s| s == old) else {
        return false;
    };
    // The replacement occupies the first position of either string.
    if let Some(other) = list.iter().position(|s| s == new) {
        list[index.min(other)] = new.clone();
        if other != index {
            list.remove(index.max(other));
        }
    } else {
        list[index] = new.clone();
    }
    true
}

fn tokens(name: &str, v: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let object = target(v, cx)?;
    let element = object.downcast_ref::<Tokens>().unwrap().element.clone();
    let args = match name {
        "item" => {
            let index = required(args, 0)?.to_u32(cx)? as usize;
            return Ok(items(&object, |v| v.get(index).cloned())
                .map(Into::into)
                .unwrap_or_else(JsValue::null));
        }
        "toString" => return Ok(attr(&element, "class").unwrap_or_default().into()),
        "contains" => {
            let token = required(args, 0)?.to_string(cx)?;
            return Ok(items(&object, |v| v.contains(&token)).into());
        }
        "supports" => {
            required(args, 0)?.to_string(cx)?;
            return Err(invalid("DOMTokenList has no supported tokens."));
        }
        "replace" => {
            required(args, 1)?;
            &args[..2]
        }
        "toggle" => {
            required(args, 0)?;
            let word = args[0].to_string(cx)?;
            validate(&word, cx)?;
            let has = items(&object, |v| v.contains(&word));
            let want = args
                .get(1)
                .filter(|v| !v.is_undefined())
                .map_or(!has, JsValue::to_boolean);
            if want != has {
                let mut list = items(&object, |v| v.to_vec());
                if want {
                    list.push(word);
                } else {
                    list.retain(|s| s != &word);
                }
                change_attr(&element, "class".into(), Some(serialize(&list)), cx)?;
            }
            return Ok(want.into());
        }
        _ => args,
    };
    let words = args
        .iter()
        .map(|v| v.to_string(cx))
        .collect::<JsResult<Vec<_>>>()?;
    // replace checks both empty strings before testing either for spaces.
    if name == "replace" && words[1].is_empty() {
        return Err(event::exception("SyntaxError", cx)?);
    }
    for word in &words {
        validate(word, cx)?;
    }
    let mut list = items(&object, |v| v.to_vec());
    let mut result = JsValue::undefined();
    match name {
        "add" => {
            let mut seen: HashSet<_> = list.iter().cloned().collect();
            list.extend(words.into_iter().filter(|v| seen.insert(v.clone())));
        }
        "remove" => {
            if attr(&element, "class").is_none() {
                return Ok(result);
            }
            let removed: HashSet<_> = words.into_iter().collect();
            list.retain(|v| !removed.contains(v));
        }
        "replace" => {
            if !replace(&mut list, &words[0], &words[1]) {
                return Ok(false.into());
            }
            result = true.into();
        }
        _ => unreachable!(),
    }
    change_attr(&element, "class".into(), Some(serialize(&list)), cx)?;
    Ok(result)
}

fn validate(word: &JsString, cx: &mut Context) -> JsResult<()> {
    if word.is_empty() {
        return Err(event::exception("SyntaxError", cx)?);
    }
    if word.iter().any(space) {
        return Err(event::exception("InvalidCharacterError", cx)?);
    }
    Ok(())
}
impl Class for Tokens {
    const NAME: &'static str = "DOMTokenList";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (name, len) in [
            ("add", 0),
            ("remove", 0),
            ("replace", 2),
            ("toggle", 1),
            ("contains", 1),
            ("item", 1),
            ("supports", 1),
            ("toString", 0),
        ] {
            class.method(
                JsString::from(name),
                len,
                NativeFunction::from_copy_closure(move |v, args, cx| tokens(name, v, args, cx)),
            );
        }
        let len = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, _, cx| {
                Ok(items(&target(v, cx)?, |items| items.len()).into())
            }),
        )
        .build();
        let value = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, _, cx| {
                Ok(attr(&element_of(v, cx)?, "class")
                    .unwrap_or_default()
                    .into())
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, args, cx| {
                change_attr(
                    &element_of(v, cx)?,
                    "class".into(),
                    Some(required(args, 0)?.to_string(cx)?),
                    cx,
                )?;
                Ok(JsValue::undefined())
            }),
        )
        .build();
        class
            .accessor(js_string!("length"), Some(len), None, ACCESS)
            .accessor(js_string!("value"), Some(value), Some(set), ACCESS);
        Ok(())
    }
}

fn indexed(args: &[JsValue], cx: &mut Context) -> JsResult<Option<JsString>> {
    let PropertyKey::Index(i) = args[1].to_property_key(cx)? else {
        return Ok(None);
    };
    Ok(items(&args[0].as_object().unwrap(), |v| {
        v.get(i.get() as usize).cloned()
    }))
}

// Web IDL indexed properties are read-only even when their index is
// currently absent. Other keys follow ordinary receiver semantics.
pub(super) fn classes(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if let Some(list) = get(o, |n| n.classes.clone()) {
        return Ok(list.into());
    }
    let target = Tokens::from_data(
        Tokens {
            element: o.clone(),
            source: None,
            words: vec![],
        },
        cx,
    )?;
    let list: JsObject = JsProxy::builder(target.clone())
        .get(|_, args, cx| {
            if let Some(word) = indexed(args, cx)? {
                return Ok(word.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().get.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .has(|_, args, cx| {
            if indexed(args, cx)?.is_some() {
                return Ok(true.into());
            }
            args[0]
                .as_object()
                .unwrap()
                .has_property(args[1].to_property_key(cx)?, cx)
                .map(Into::into)
        })
        .get_own_property_descriptor(|_, args, cx| {
            if let Some(word) = indexed(args, cx)? {
                return Ok(ObjectInitializer::new(cx)
                    .property(js_string!("value"), word, Attribute::all())
                    .property(js_string!("writable"), false, Attribute::all())
                    .property(js_string!("configurable"), true, Attribute::all())
                    .property(js_string!("enumerable"), true, Attribute::all())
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
            if matches!(args[1].to_property_key(cx)?, PropertyKey::Index(_)) {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().set.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .define_property(|_, args, cx| {
            if matches!(args[1].to_property_key(cx)?, PropertyKey::Index(_)) {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().define.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .delete_property(|_, args, cx| {
            if indexed(args, cx)?.is_some() {
                return Ok(false.into());
            }
            let f = cx.get_data::<Bindings>().unwrap().delete.clone();
            f.call(&JsValue::undefined(), args, cx)
        })
        .prevent_extensions(|_, _, _| Ok(false.into()))
        .own_keys(|_, args, cx| {
            let target = args[0].as_object().unwrap();
            let len = items(&target, |v| v.len());
            let keys = (0..len)
                .map(|i| JsValue::from(JsString::from(i.to_string())))
                .chain(target.own_property_keys(cx)?.into_iter().map(JsValue::from));
            Ok(JsArray::from_iter(keys, cx).into())
        })
        .build(cx)?
        .into();
    let targets = cx.get_data::<Bindings>().unwrap().targets.clone();
    targets.set(&list, target.into(), cx)?;
    update(o, |n| n.classes = Some(list.clone()));
    Ok(list.into())
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Tokens>()?;
    let proto = cx.get_global_class::<Tokens>().unwrap().prototype();
    let array = cx.intrinsics().constructors().array().prototype();
    for name in ["keys", "entries", "values", "forEach"] {
        let key = JsString::from(name);
        proto.create_data_property_or_throw(key.clone(), array.get(key, cx)?, cx)?;
    }
    proto.define_property_or_throw(
        JsSymbol::iterator(),
        PropertyDescriptor::builder()
            .value(array.get(JsSymbol::iterator(), cx)?)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    proto.define_property_or_throw(
        JsSymbol::to_string_tag(),
        PropertyDescriptor::builder()
            .value(js_string!("DOMTokenList"))
            .configurable(true),
        cx,
    )?;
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

#[test]
#[ignore = "requires upstream/compare-classes.sh"]
fn blink_classes() {
    fn check(words: &[JsString], data: &mut impl Iterator<Item = u16>, code: u16) {
        assert_eq!(
            words.len(),
            usize::from(data.next().unwrap()),
            "U+{code:04X}"
        );
        for word in words {
            let len = usize::from(data.next().unwrap());
            assert!(word.iter().eq(data.by_ref().take(len)), "U+{code:04X}");
        }
    }
    let bytes = std::fs::read(std::env::var_os("BLINK_CLASS_VECTORS").unwrap()).unwrap();
    let (pairs, remainder) = bytes.as_chunks::<2>();
    assert!(remainder.is_empty());
    let mut data = pairs.iter().copied().map(u16::from_le_bytes);
    for code in 0..=u16::MAX {
        let prefix = if code & 1 != 0 {
            "b a b\t"
        } else {
            " a b a\x0c"
        };
        let input: Vec<u16> = prefix
            .encode_utf16()
            .chain([code])
            .chain("\nc\r\nd a ".encode_utf16())
            .collect();
        let mut words = split(&JsString::from(input.as_slice()), false);
        check(&words, &mut data, code);
        let token = |i: u16| JsString::from(&[97 + i % 5][..]);
        let changed = replace(&mut words, &token(code / 2), &token(code / 10));
        assert_eq!(u16::from(changed), data.next().unwrap(), "U+{code:04X}");
        check(&words, &mut data, code);
    }
    assert!(data.next().is_none());
}
