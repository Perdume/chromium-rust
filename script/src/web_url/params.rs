mod body;
pub(crate) use body::{decode_form, encode_body, form_query};
// Blink URLSearchParams and HTML FormData. Both
// interfaces have a live ordered pair iterator but distinct receiver brands.
use super::{form::Pairs, *};
use crate::pair_iterable::PairIterable;
use boa_engine::JsSymbol;
use boa_engine::object::{JsObject, builtins::JsArray};

#[derive(Clone, Trace, Finalize, PartialEq)]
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

// Fill the native entry list without invoking script-overridable append().
// The event receives a distinct FormData. The constructor snapshots its
// post-dispatch list, keeping File identities intact.
#[derive(Default)]
pub(crate) struct FormEntries(Entries);
impl FormEntries {
    #[cfg(test)]
    pub(crate) fn text_pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(key, value)| {
            let Entry::Text(s) = value else {
                panic!("unexpected file in text list")
            };
            (key.as_str(), s.as_str())
        })
    }
    pub(crate) fn text(&mut self, key: &str, value: impl Into<String>) {
        self.0.push((key.to_owned(), Entry::Text(value.into())));
    }
    pub(crate) fn empty_file(&mut self, key: &str, cx: &mut Context) -> JsResult<()> {
        let file = crate::blob::file_from_bytes(
            String::new(),
            "application/octet-stream".into(),
            vec![],
            cx,
        )?;
        self.0.push((key.to_owned(), Entry::File(file)));
        Ok(())
    }
    pub(crate) fn into_object(self, cx: &mut Context) -> JsResult<JsObject> {
        List::<true>::from_data(
            List {
                entries: self.0,
                owner: None,
            },
            cx,
        )
    }
}
pub(crate) fn is_form_data(o: &JsObject) -> bool {
    o.is::<List<true>>()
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
        if matches!(action, "forEach" | "keys" | "values" | "entries") {
            return Self::iterate(action, obj, this, args, cx);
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
}

impl<const FORM: bool> PairIterable for List<FORM> {
    fn at(&self, index: usize) -> Option<(JsValue, JsValue)> {
        self.entries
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
            if arg.is_undefined() {
                let second = args.get_or_undefined(1);
                if !second.is_null_or_undefined() {
                    crate::events::dom::html_element(second)?;
                }
                Entries::new()
            } else {
                let data = crate::events::dom::form_data(arg, args.get_or_undefined(1), cx)?;
                data.downcast_ref::<List<true>>().unwrap().entries.clone()
            }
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

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    crate::pair_iterable::register::<List<false>>(cx)?;
    crate::pair_iterable::register::<List<true>>(cx)
}
