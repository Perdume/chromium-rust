// Blink URLSearchParams and HTML FormData. Both
// interfaces have a live ordered pair iterator but distinct receiver brands.
use super::{form::Pairs, *};
use boa_engine::{
    JsSymbol,
    builtins::iterable::create_iter_result_object,
    object::{JsObject, builtins::JsArray},
    property::PropertyDescriptor,
};

#[derive(Trace, Finalize, PartialEq)]
enum Entry {
    Text(String),
    File(JsObject),
}

impl Entry {
    fn value(&self) -> JsValue {
        match self {
            Self::Text(text) => string(text),
            Self::File(file) => file.clone().into(),
        }
    }
}

type Entries = Vec<(String, Entry)>;

fn text_entries(pairs: Pairs) -> Entries {
    pairs
        .into_iter()
        .map(|(k, v)| (k, Entry::Text(v)))
        .collect()
}

fn query(entries: &Entries) -> String {
    form::serialize_fields(entries.iter().map(|(k, v)| {
        let Entry::Text(text) = v else {
            unreachable!("URLSearchParams holds only strings")
        };
        (k.as_str(), text.as_str())
    }))
}

#[derive(JsData, Trace, Finalize)]
struct List<const FORM: bool> {
    entries: Entries,
    owner: Option<JsObject>,
}

type Params = List<false>;

pub(super) fn search_params(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = this.as_object().ok_or_else(receiver)?;
    let mut record = obj.downcast_mut::<WebUrl>().ok_or_else(receiver)?;
    if let Some(existing) = &record.params {
        return Ok(existing.clone().into());
    }
    let entries = text_entries(form::parse(record.url.query().unwrap_or_default()));
    let result = Params::from_data(
        Params {
            entries,
            owner: Some(obj.clone()),
        },
        cx,
    )?;
    record.params = Some(result.clone());
    Ok(result.into())
}

pub(super) fn refresh(record: &WebUrl, query: &str) {
    if let Some(params) = &record.params {
        params.downcast_mut::<Params>().unwrap().entries = text_entries(form::parse(query));
    }
}

fn string(s: &str) -> JsValue {
    JsString::from(s).into()
}

fn missing() -> JsNativeError {
    JsNativeError::typ().with_message("Missing required argument")
}

impl<const FORM: bool> List<FORM> {
    fn object(this: &JsValue) -> JsResult<JsObject> {
        Ok(this
            .as_object()
            .filter(|o| o.is::<Self>())
            .ok_or_else(receiver)?)
    }

    fn call(action: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let obj = Self::object(this)?;
        // Coercion and callbacks can invoke other methods of this list.
        // Do not hold a borrow across either operation.
        if action == "forEach" {
            let callback = args
                .get_or_undefined(0)
                .as_callable()
                .ok_or_else(|| JsNativeError::typ().with_message("Expected callable"))?;
            let mut index = 0;
            while let Some((key, value)) = Self::at(&obj, index) {
                callback.call(args.get_or_undefined(1), &[value, key, this.clone()], cx)?;
                index += 1;
            }
            return Ok(JsValue::undefined());
        }
        if matches!(action, "keys" | "values" | "entries") {
            let proto = cx.get_data::<Iterators>().unwrap().0[usize::from(FORM)].clone();
            let mode = match action {
                "keys" => Mode::Keys,
                "values" => Mode::Values,
                _ => Mode::Entries,
            };
            return Ok(JsObject::from_proto_and_data(
                proto,
                Cursor::<FORM> {
                    list: Some(obj),
                    index: 0,
                    mode,
                },
            )
            .into());
        }
        let needs_value = matches!(action, "set" | "append");
        if needs_value && args.len() < 2 {
            return Err(missing().into());
        }
        let name = if matches!(action, "size" | "sort" | "toString") {
            String::new()
        } else {
            args.first()
                .ok_or_else(missing)?
                .to_string(cx)?
                .to_std_string_lossy()
        };
        let value = if needs_value && FORM {
            Some(
                match crate::blob::form_file(&args[1], args.get_or_undefined(2), cx)? {
                    Some(file) => Entry::File(file),
                    None if args.len() >= 3 => {
                        return Err(JsNativeError::typ()
                            .with_message("A filename requires a Blob")
                            .into());
                    }
                    None => Entry::Text(args[1].to_string(cx)?.to_std_string_lossy()),
                },
            )
        } else if needs_value
            || (!FORM
                && matches!(action, "has" | "delete")
                && !args.get_or_undefined(1).is_undefined())
        {
            Some(Entry::Text(args[1].to_string(cx)?.to_std_string_lossy()))
        } else {
            None
        };
        let mut list = obj.downcast_mut::<Self>().unwrap();
        let pairs = &mut list.entries;
        let matches = |(key, stored): &(String, Entry)| {
            *key == name && value.as_ref().is_none_or(|v| stored == v)
        };
        match action {
            "size" => return Ok(pairs.len().into()),
            "toString" => return Ok(JsString::from(query(pairs)).into()),
            "has" => return Ok(pairs.iter().any(matches).into()),
            "get" => {
                return Ok(pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map_or_else(JsValue::null, |(_, v)| v.value()));
            }
            "getAll" => {
                return Ok(JsArray::from_iter(
                    pairs
                        .iter()
                        .filter(|(k, _)| *k == name)
                        .map(|(_, v)| v.value()),
                    cx,
                )
                .into());
            }
            "append" => pairs.push((name, value.unwrap())),
            "delete" => pairs.retain(|pair| !matches(pair)),
            "set" => {
                let mut replacement = value;
                pairs.retain_mut(|(key, v)| {
                    if *key != name {
                        return true;
                    }
                    if let Some(first) = replacement.take() {
                        *v = first;
                        true
                    } else {
                        false
                    }
                });
                if let Some(v) = replacement {
                    pairs.push((name, v))
                }
            }
            // Web IDL sorts by UTF-16 code units. Preserve duplicate order.
            "sort" => pairs.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16())),
            _ => unreachable!(),
        }
        // Run update steps even for a no-op delete or sort. An empty list
        // removes the query delimiter. Do not feed the change back to us.
        if let Some(owner) = &list.owner {
            let query = query(&list.entries);
            set_suffix(
                &mut owner.downcast_mut::<WebUrl>().unwrap().url,
                "search",
                &query,
            );
        }
        Ok(JsValue::undefined())
    }

    fn at(list: &JsObject, index: usize) -> Option<(JsValue, JsValue)> {
        list.downcast_ref::<Self>()?
            .entries
            .get(index)
            .map(|(key, value)| (string(key), value.value()))
    }
}

impl<const FORM: bool> Class for List<FORM> {
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    const NAME: &'static str = if FORM { "FormData" } else { "URLSearchParams" };
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let arg = args.get_or_undefined(0);
        let entries = if FORM {
            if !arg.is_undefined() {
                return Err(JsNativeError::typ()
                    .with_message("Expected HTMLFormElement")
                    .into());
            }
            Entries::new()
        } else {
            text_entries(init::pairs(arg, cx)?)
        };
        Ok(Self {
            entries,
            owner: None,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (key, len) in [
            ("append", 2),
            ("delete", 1),
            ("get", 1),
            ("getAll", 1),
            ("has", 1),
            ("set", 2),
            ("sort", 0),
            ("toString", 0),
            ("forEach", 1),
            ("keys", 0),
            ("values", 0),
            ("entries", 0),
        ] {
            if FORM && matches!(key, "sort" | "toString") {
                continue;
            }
            class.method(
                JsString::from(key),
                len,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    Self::call(key, this, args, cx)
                }),
            );
        }
        if !FORM {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_fn_ptr(|this, args, cx| Self::call("size", this, args, cx)),
            )
            .build();
            class.accessor(
                js_string!("size"),
                Some(getter),
                None,
                Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
            );
        }
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Keys,
    Values,
    Entries,
}

#[derive(JsData, Trace, Finalize)]
struct Cursor<const FORM: bool> {
    list: Option<JsObject>,
    index: usize,
    #[unsafe_ignore_trace]
    mode: Mode,
}

impl<const FORM: bool> Cursor<FORM> {
    fn next(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object().ok_or_else(receiver)?;
        let mut state = object.downcast_mut::<Self>().ok_or_else(receiver)?;
        let Some((key, value)) = state
            .list
            .as_ref()
            .and_then(|list| List::<FORM>::at(list, state.index))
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

struct Iterators([JsObject; 2]);

fn register<const FORM: bool>(cx: &mut Context) -> JsResult<JsObject> {
    cx.register_global_class::<List<FORM>>()?;
    let proto = cx.get_global_class::<List<FORM>>().unwrap().prototype();
    let entries = proto.get(js_string!("entries"), cx)?;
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
    let next = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(Cursor::<FORM>::next),
    )
    .name(js_string!("next"))
    .build();
    iterator.define_property_or_throw(
        js_string!("next"),
        PropertyDescriptor::builder()
            .value(next)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    iterator.define_property_or_throw(
        JsSymbol::to_string_tag(),
        PropertyDescriptor::builder()
            .value(JsString::from(format!("{} Iterator", List::<FORM>::NAME)))
            .configurable(true),
        cx,
    )?;
    Ok(iterator)
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    let iterators = Iterators([register::<false>(cx)?, register::<true>(cx)?]);
    cx.insert_data(iterators);
    Ok(())
}
