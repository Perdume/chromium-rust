pub(in crate::events) mod typed;
// Blink CSSStyleDeclaration / CSSComputedStyleDeclaration. The JS wrapper
// retains the element, not a copy of its attributes or computed values.
use super::*;
use indexed::Indexed;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashSet,
    io::{self, Write},
    rc::Rc,
};

struct Registry {
    properties: HashSet<String>,
    proto: JsObject,
    names: RefCell<Option<(Declaration, Rc<Value>)>>,
    snapshot: RefCell<Option<(JsObject, Rc<Value>)>>,
    shorthands: RefCell<std::collections::HashMap<String, bool>>,
}

pub(crate) fn invalidate(cx: &Context) {
    if let Some(reg) = cx.get_data::<Registry>() {
        reg.names.borrow_mut().take();
        reg.snapshot.borrow_mut().take();
    }
}

#[derive(Clone, Trace, Finalize, JsData)]
struct Declaration {
    element: JsObject,
    // None is inline. An empty string requests the element itself.
    pseudo: Option<String>,
}

pub(in crate::events) fn active(cx: &Context) -> bool {
    cx.get_data::<Registry>().is_some()
}

// ParseCSSPropertyID in css_style_declaration.cc. Don't accept an uppercase
// initial except in Webkit*, or mix camel case and dashed names.
pub(in crate::events) fn property_name(key: &str) -> Option<String> {
    let mut chars = key.chars();
    let first = chars.next()?;
    let mut css = String::with_capacity(key.len());
    if key.starts_with("webkit") || key.starts_with("Webkit") {
        css.push('-')
    } else if first.is_ascii_uppercase() {
        return None;
    }
    css.push(first.to_ascii_lowercase());
    let mut upper = first.is_ascii_uppercase();
    let mut dash = false;
    for c in chars {
        if c.is_ascii_uppercase() {
            upper = true;
            css.push('-')
        } else if c == '-' {
            dash = true
        }
        css.push(c.to_ascii_lowercase());
    }
    (!(upper && dash)).then_some(css)
}

pub(in crate::events) fn request(data: Value) -> JsResult<Value> {
    let frame = json!({"cssom":data}).to_string();
    if frame.len() > 8_000_000 {
        return Err(invalid("CSS declaration too large"));
    }
    {
        let mut out = io::stdout().lock();
        writeln!(out, "{frame}")
            .and_then(|_| out.flush())
            .map_err(|_| invalid("CSS write failed"))?;
    }
    let mut response = String::new();
    io::stdin()
        .read_line(&mut response)
        .map_err(|_| invalid("CSS read failed"))?;
    serde_json::from_str(&response).map_err(|_| invalid("Invalid CSS response"))
}
fn css(o: &JsObject) -> String {
    sheets::rules::declarations(o)
        .unwrap_or_else(|| attr(o, "style").unwrap_or_default().to_std_string_lossy())
}
fn commit(o: &JsObject, text: &str, cx: &mut Context) -> JsResult<()> {
    if o.is::<sheets::rules::Entry>() {
        sheets::rules::set_declarations(o, text, cx);
        return Ok(());
    }
    change_attr(o, "style".into(), Some(JsString::from(text)), cx)
}
pub(super) fn rule_style(o: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    if !active(cx) {
        return Err(invalid("CSS parser unavailable"));
    }
    Declaration {
        element: o.clone(),
        pseudo: None,
    }
    .wrap(cx)
}
fn string(v: &Value) -> JsValue {
    JsString::from(v.as_str().unwrap_or("")).into()
}
fn nullable_string(v: &JsValue, cx: &mut Context) -> JsResult<String> {
    if v.is_null() {
        Ok(String::new())
    } else {
        Ok(v.to_string(cx)?.to_std_string_lossy())
    }
}

pub(super) fn set_text(o: &JsObject, text: &JsString, cx: &mut Context) -> JsResult<()> {
    let answer = request(
        json!({"op":"text","keyframe":sheets::rules::is_keyframe(o),"css":text.to_std_string_lossy()}),
    )?;
    if let Some(s) = answer.as_str() {
        commit(o, s, cx)?
    }
    Ok(())
}

impl Declaration {
    fn wrap(self, cx: &mut Context) -> JsResult<JsObject> {
        let proto = cx.get_data::<Registry>().unwrap().proto.clone();
        let target = ObjectInitializer::with_native_data_and_proto(self, proto, cx).build();
        indexed::wrap::<Self>(target, cx)
    }
    fn of(target: &JsObject) -> Self {
        target.downcast_ref::<Self>().unwrap().clone()
    }
    fn receiver(this: &JsValue, cx: &mut Context) -> JsResult<Self> {
        Ok(Self::of(&indexed::target::<Self>(this, cx)?))
    }
    fn writable(&self, cx: &mut Context) -> JsResult<()> {
        if self.pseudo.is_some() {
            return Err(event::exception("NoModificationAllowedError", cx)?);
        }
        Ok(())
    }
    // Iteration over computed longhands must not flush the entire document
    // for each index. Cache only names, until a DOM mutation or host turn.
    fn names(&self, cx: &mut Context) -> JsResult<Rc<Value>> {
        if let Some((d, names)) = cx.get_data::<Registry>().unwrap().names.borrow().as_ref()
            && d.element == self.element
            && d.pseudo == self.pseudo
        {
            return Ok(names.clone());
        }
        let names = Rc::new(self.query("list", "", cx)?);
        *cx.get_data::<Registry>().unwrap().names.borrow_mut() =
            Some((self.clone(), names.clone()));
        Ok(names)
    }
    fn query(&self, op: &str, key: &str, cx: &mut Context) -> JsResult<Value> {
        let o = &self.element;
        if let Some(pseudo) = &self.pseudo {
            if op == "priority" || op == "text" || pseudo == "invalid" {
                return Ok(Value::Null);
            }
            // Synchronize before looking up the slot. This includes elements
            // created and inserted during the current JavaScript turn.
            if fonts::measure(Some(o), None, cx)?.is_null() {
                return Ok(Value::Null);
            }
            let slot = cx
                .get_data::<fonts::Host>()
                .and_then(|h| h.nodes.try_borrow().ok()?.iter().position(|el| el == o));
            return request(
                json!({"op":"computed","typed":op=="typed","slot":slot,"property":key,"pseudo":pseudo}),
            );
        }
        request(
            json!({"op":op,"keyframe":sheets::rules::is_keyframe(o),"css":css(o),"property":key}),
        )
    }
    fn get(&self, key: &str, cx: &mut Context) -> JsResult<JsValue> {
        if key.is_empty() {
            return Ok(js_string!("").into());
        }
        Ok(string(&self.query("get", key, cx)?))
    }
    fn set(&self, key: &str, value: &str, priority: &str, cx: &mut Context) -> JsResult<JsValue> {
        self.writable(cx)?;
        let o = &self.element;
        let removed = value.is_empty();
        let important = priority.eq_ignore_ascii_case("important");
        if !important && !priority.is_empty() {
            return Ok(JsValue::undefined());
        }
        let reply = request(
            json!({"op":if removed{"remove"}else{"set"},"keyframe":sheets::rules::is_keyframe(o),"css":css(o),"property":key,"value":value,"important":important}),
        )?;
        let updated = if removed { &reply[0] } else { &reply };
        if let Some(text) = updated.as_str() {
            commit(o, text, cx)?;
        }
        Ok(string(&reply[1]))
    }
}
impl Indexed for Declaration {
    fn property(key: &JsString, cx: &Context) -> Option<String> {
        let name = if key == "cssFloat" {
            "float".to_owned()
        } else {
            property_name(&key.to_std_string_lossy())?
        };
        cx.get_data::<Registry>()?
            .properties
            .contains(&name)
            .then_some(name)
    }
    fn read_property(target: &JsObject, name: &str, cx: &mut Context) -> JsResult<JsValue> {
        Self::of(target).get(name, cx)
    }
    fn write_property(
        target: &JsObject,
        name: &str,
        value: &JsValue,
        cx: &mut Context,
    ) -> JsResult<bool> {
        let d = Self::of(target);
        let value = nullable_string(value, cx)?;
        d.set(name, &value, "", cx)?;
        Ok(true)
    }
    fn index(t: &JsObject, i: usize, cx: &mut Context) -> Option<JsValue> {
        let list = Self::of(t).names(cx).ok()?;
        list.get(i).map(string)
    }
    fn keys(_: &JsObject) -> (usize, Vec<JsString>) {
        (0, vec![])
    }
    fn enumerate(t: &JsObject, cx: &mut Context) -> JsResult<(usize, Vec<JsString>)> {
        let names = Self::of(t).names(cx)?;
        Ok((names.as_array().map_or(0, Vec::len), vec![]))
    }
}

pub(super) fn inline(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    if let Some(v) = get(o, |n| n.inline_style.clone()) {
        return Ok(v.into());
    }
    let value = Declaration {
        element: o.clone(),
        pseudo: None,
    }
    .wrap(cx)?;
    update(o, |n| n.inline_style = Some(value.clone()));
    Ok(value.into())
}
fn computed(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let element = node(required(args, 0)?)?;
    if kind(&element) != 1 {
        return Err(invalid("Expected Element"));
    }
    let pseudo = match args.get(1) {
        Some(v) if !v.is_null_or_undefined() => {
            v.to_string(cx)?.to_std_string_lossy().to_ascii_lowercase()
        }
        _ => String::new(),
    };
    let pseudo = if let Some(s) = pseudo.strip_prefix(':') {
        let mut parser = cssparser::Parser::new(s.strip_prefix(':').unwrap_or(s));
        match parser.next_including_whitespace().cloned() {
            Ok(cssparser::Token::Ident(name))
                if parser.next_including_whitespace().is_err()
                    && (name.eq_ignore_ascii_case("before")
                        || name.eq_ignore_ascii_case("after")) =>
            {
                name.to_ascii_lowercase()
            }
            _ => "invalid".into(),
        }
    } else {
        String::new()
    };
    Ok(Declaration {
        element,
        pseudo: Some(pseudo),
    }
    .wrap(cx)?
    .into())
}

pub(crate) fn install(names: &Value, cx: &mut Context) -> JsResult<()> {
    let Some(names) = names.as_array() else {
        return Ok(());
    };
    let properties = names
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let base = cx.intrinsics().constructors().object().prototype();
    let proto = prototype("CSSStyleDeclaration", 255, &base, cx)?;
    for (name, len) in [
        ("item", 1),
        ("getPropertyValue", 1),
        ("getPropertyPriority", 1),
        ("removeProperty", 1),
        ("setProperty", 2),
    ] {
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                let d = Declaration::receiver(this, cx)?;
                let arg = required(args, 0)?;
                if name == "item" {
                    let i = arg.to_u32(cx)? as usize;
                    return Ok(string(&d.names(cx)?[i]));
                }
                let key = arg.to_string(cx)?.to_std_string_lossy();
                match name {
                    "getPropertyValue" => d.get(&key, cx),
                    "getPropertyPriority" => Ok(string(&d.query("priority", &key, cx)?)),
                    "removeProperty" => d.set(&key, "", "", cx),
                    _ => {
                        let value = nullable_string(required(args, 1)?, cx)?;
                        let priority = match args.get(2) {
                            Some(v) if !v.is_undefined() => nullable_string(v, cx)?,
                            _ => String::new(),
                        };
                        d.set(&key, &value, &priority, cx)?;
                        Ok(JsValue::undefined())
                    }
                }
            }),
        )
        .name(name)
        .length(len)
        .build();
        proto.create_data_property_or_throw(JsString::from(name), f, cx)?;
    }
    for name in ["cssText", "length", "parentRule"] {
        let get = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| {
                let d = Declaration::receiver(this, cx)?;
                match name {
                    "length" => Ok(d.names(cx)?.as_array().map_or(0, Vec::len).into()),
                    "parentRule" => Ok(nullable(
                        d.element
                            .is::<sheets::rules::Entry>()
                            .then_some(d.element.clone()),
                    )),
                    _ => Ok(string(&d.query("text", "", cx)?)),
                }
            }),
        )
        .build();
        let mut desc = PropertyDescriptor::builder()
            .get(get)
            .configurable(true)
            .enumerable(true);
        if name == "cssText" {
            let set = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_fn_ptr(|this, args, cx| {
                    let d = Declaration::receiver(this, cx)?;
                    let text = args.get_or_undefined(0).to_string(cx)?;
                    d.writable(cx)?;
                    set_text(&d.element, &text, cx)?;
                    Ok(JsValue::undefined())
                }),
            )
            .length(1)
            .build();
            desc = desc.set(set);
        }
        proto.define_property_or_throw(JsString::from(name), desc, cx)?;
    }
    let iter = boa_engine::JsSymbol::iterator();
    let values = cx
        .intrinsics()
        .constructors()
        .array()
        .prototype()
        .get(iter.clone(), cx)?;
    proto.create_data_property_or_throw(iter, values, cx)?;
    cx.insert_data(Registry {
        proto,
        properties,
        names: RefCell::default(),
        snapshot: RefCell::default(),
        shorthands: RefCell::default(),
    });
    cx.register_global_builtin_callable(
        js_string!("getComputedStyle"),
        1,
        NativeFunction::from_fn_ptr(computed),
    )
}

#[test]
#[ignore = "requires upstream/compare-cssom.sh"]
fn blink_property_names() {
    let text = std::fs::read_to_string(std::env::var("BLINK_CSSOM_VECTORS").unwrap()).unwrap();
    assert!(text.lines().count() > 2000);
    for line in text.lines() {
        let (input, expected) = line.split_once('\t').unwrap();
        assert_eq!(
            property_name(input).as_deref().unwrap_or("!"),
            expected,
            "{input}"
        );
    }
    println!("{} CSSOM names", text.lines().count());
}
