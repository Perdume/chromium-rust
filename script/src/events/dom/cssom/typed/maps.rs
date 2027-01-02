// StylePropertyMapReadOnlyMainThread / StylePropertyMap. Each wrapper
// points at the same element or rule as its CSSStyleDeclaration.
use super::*;

#[derive(Trace, Finalize, JsData)]
struct ReadOnly(Declaration);
#[derive(Trace, Finalize, JsData)]
struct Writable(Declaration);

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<ReadOnly>()?;
    register::<Writable, ReadOnly>(cx)
}
pub(in crate::events::dom) fn writable(o: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    Writable::from_data(
        Writable(Declaration {
            element: o.clone(),
            pseudo: None,
        }),
        cx,
    )
}
pub(in crate::events::dom) fn element_map(
    o: &JsObject,
    computed: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    if kind(o) != 1 || !active(cx) {
        return Err(invalid("Expected element with a CSS parser"));
    }
    if let Some(map) = get(o, |n| {
        if computed {
            n.computed_map.clone()
        } else {
            n.typed_style.clone()
        }
    }) {
        return Ok(map.into());
    }
    let map = if computed {
        ReadOnly::from_data(
            ReadOnly(Declaration {
                element: o.clone(),
                pseudo: Some(String::new()),
            }),
            cx,
        )?
    } else {
        writable(o, cx)?
    };
    update(o, |n| {
        if computed {
            n.computed_map = Some(map.clone())
        } else {
            n.typed_style = Some(map.clone())
        }
    });
    Ok(map.into())
}

fn declaration(this: &JsValue) -> JsResult<Declaration> {
    if let Some(o) = this.as_object() {
        if let Some(map) = o.downcast_ref::<ReadOnly>() {
            return Ok(map.0.clone());
        }
        if let Some(map) = o.downcast_ref::<Writable>() {
            return Ok(map.0.clone());
        }
    }
    Err(invalid("Expected StylePropertyMapReadOnly"))
}

fn snapshot(d: &Declaration, cx: &mut Context) -> JsResult<Rc<Value>> {
    if let Some((el, data)) = cx
        .get_data::<Registry>()
        .unwrap()
        .snapshot
        .borrow()
        .as_ref()
        && el == &d.element
    {
        return Ok(data.clone());
    }
    let data = Rc::new(d.query("typed", "", cx)?);
    *cx.get_data::<Registry>().unwrap().snapshot.borrow_mut() =
        Some((d.element.clone(), data.clone()));
    Ok(data)
}
fn read(d: &Declaration, p: &Property, cx: &mut Context) -> JsResult<Vec<JsValue>> {
    if d.pseudo.is_some() && !p.shorthand {
        let values = snapshot(d, cx)?;
        if let Some(text) = values[&p.name].as_str() {
            return p.values(text, cx);
        }
        if p.name.starts_with("--") || values.is_null() {
            return Ok(vec![]);
        }
    }
    let value = d.query("get", &p.name, cx)?;
    match value.as_str() {
        None | Some("") => Ok(Vec::new()),
        Some(text) => p.values(text, cx),
    }
}
fn iterate(this: &JsValue, args: &[JsValue], mode: &str, cx: &mut Context) -> JsResult<JsValue> {
    let d = declaration(this)?;
    let callback = if mode == "forEach" {
        Some(
            required(args, 0)?
                .as_callable()
                .ok_or_else(|| invalid("Expected a callback"))?,
        )
    } else {
        None
    };
    let names = d.names(cx)?;
    let mut entries = Vec::new();
    let mut keys = names
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if d.pseudo.is_some() {
        keys.sort_by(|a, b| {
            let group = |s: &str| {
                if s.starts_with("--") {
                    2
                } else if s.starts_with('-') {
                    1
                } else {
                    0
                }
            };
            group(a)
                .cmp(&group(b))
                .then_with(|| a.encode_utf16().cmp(b.encode_utf16()))
        });
    }
    for name in keys {
        let key: JsValue = JsString::from(name).into();
        if mode == "keys" {
            entries.push((key, JsValue::undefined()));
            continue;
        }
        // The property list only contains expanded longhands and custom properties.
        let prop = Property {
            name: name.to_owned(),
            shorthand: false,
        };
        let values = read(&d, &prop, cx)?;
        entries.push((key, JsArray::from_iter(values, cx).into()));
    }
    if let Some(callback) = callback {
        for (key, values) in entries {
            callback.call(args.get_or_undefined(1), &[values, key, this.clone()], cx)?;
        }
        return Ok(JsValue::undefined());
    }
    let items: Vec<JsValue> = entries
        .into_iter()
        .map(|(key, value)| match mode {
            "keys" => key,
            "values" => value,
            _ => JsArray::from_iter([key, value], cx).into(),
        })
        .collect();
    JsArray::from_iter(items, cx).values(cx)
}
impl Class for ReadOnly {
    const NAME: &'static str = "StylePropertyMapReadOnly";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag::<Self>(c);
        let size = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, cx| {
                Ok(declaration(this)?
                    .names(cx)?
                    .as_array()
                    .map_or(0, Vec::len)
                    .into())
            }),
        )
        .build();
        c.accessor(js_string!("size"), Some(size), None, ACCESS);
        for mode in ["get", "getAll", "has"] {
            c.method(
                JsString::from(mode),
                1,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let d = declaration(this)?;
                    let name = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                    let p = Property::resolve(name, cx)?;
                    let values = read(&d, &p, cx)?;
                    Ok(match mode {
                        "has" => (!values.is_empty()).into(),
                        "getAll" => JsArray::from_iter(values, cx).into(),
                        _ => values.into_iter().next().unwrap_or_else(JsValue::undefined),
                    })
                }),
            );
        }
        for mode in ["entries", "keys", "values", "forEach"] {
            let method = FunctionObjectBuilder::new(
                c.context().realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    iterate(this, args, mode, cx)
                }),
            )
            .name(mode)
            .length(usize::from(mode == "forEach"))
            .build();
            if mode == "entries" {
                c.property(JsSymbol::iterator(), method.clone(), Self::ATTRIBUTES);
            }
            c.property(JsString::from(mode), method, Attribute::all());
        }
        Ok(())
    }
}

impl Class for Writable {
    const NAME: &'static str = "StylePropertyMap";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag::<Self>(c);
        for mode in ["set", "append", "delete", "clear"] {
            c.method(
                JsString::from(mode),
                usize::from(mode != "clear"),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let d = receiver::<Self>(this)?
                        .downcast_ref::<Self>()
                        .unwrap()
                        .0
                        .clone();
                    if mode == "clear" {
                        if !css(&d.element).is_empty() {
                            commit(&d.element, "", cx)?
                        }
                    } else {
                        let key = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                        if mode == "append" && args.len() == 1 {
                            return Ok(JsValue::undefined());
                        }
                        let prop = Property::resolve(key, cx)?;
                        if mode == "delete" {
                            d.set(&prop.name, "", "", cx)?;
                        } else {
                            assign(&d, &prop, &args[1..], mode == "append", cx)?;
                        }
                    }
                    Ok(JsValue::undefined())
                }),
            );
        }
        Ok(())
    }
}

fn assign(
    d: &Declaration,
    p: &Property,
    args: &[JsValue],
    append: bool,
    cx: &mut Context,
) -> JsResult<()> {
    let list = append || args.len() > 1;
    if args.is_empty() || list && !p.list() {
        return Err(invalid("Invalid number of CSS values"));
    }
    let mut values = Vec::new();
    for arg in args {
        let raw = segments::target(arg, cx).is_some();
        let typed = arg
            .as_object()
            .is_some_and(|o| o.is::<Style>() || o.is::<Keyword>())
            || raw
            || numeric::numeric_text(arg, cx)?.is_some();
        let text = if typed {
            if let Some(o) = arg.as_object()
                && let Some(v) = o.downcast_ref::<Style>()
                && v.0 != p.name
            {
                return Err(invalid("Value belongs to another property"));
            }
            if p.name.starts_with("--") && !raw {
                return Err(invalid("Expected CSSUnparsedValue"));
            }
            serialize(arg, cx)?.to_string(cx)?.to_std_string_lossy()
        } else {
            arg.to_string(cx)?.to_std_string_lossy()
        };
        if list && (raw || segments::has_var(&text)) {
            return Err(invalid("Unexpected unparsed list member"));
        }
        p.validate(&text)?;
        values.push(text);
    }
    if append {
        // A pending substitution from a shorthand may serialize as an
        // empty longhand even though it is already present.
        if d.query("unparsed", &p.name, cx)? == true {
            return Err(invalid("Cannot append to a pending substitution"));
        }
        let old = d.query("get", &p.name, cx)?;
        if let Some(old) = old.as_str().filter(|v| !v.is_empty()) {
            if segments::has_var(old) {
                return Err(invalid("Cannot append to unresolved CSS"));
            }
            values.insert(0, old.to_owned());
        }
    }
    // Validate the entire declaration before committing a single DOM change.
    let value = values.join(", ");
    if values.len() > 1 {
        p.validate(&value)?;
    }
    d.set(&p.name, &value, "", cx)?;
    Ok(())
}
