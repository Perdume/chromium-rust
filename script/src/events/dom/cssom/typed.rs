// Blink CSSStyleValue::parse, StyleValueFactory and CSSKeywordValue.
// Ask the renderer to validate property syntax before reifying a JS value.
use super::*;
use crate::events::numeric::{self, Style, register};
use boa_engine::{JsSymbol, object::builtins::JsArray};
use cssparser::{Parser, Token};
mod maps;
mod segments;
pub(in crate::events::dom) use maps::{element_map, writable};

pub(in crate::events) fn install(cx: &mut Context) -> JsResult<()> {
    register::<Keyword, Style>(cx)?;
    segments::install(cx)?;
    maps::install(cx)
}

#[derive(Trace, Finalize, JsData)]
struct Keyword(JsString);
fn keyword(v: &JsValue, cx: &mut Context) -> JsResult<JsString> {
    let s = v.to_string(cx)?;
    if s.is_empty() {
        return Err(invalid("Empty CSS keyword"));
    }
    Ok(s)
}
fn receiver<T: Class>(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<T>())
        .ok_or_else(|| invalid("Invalid CSS receiver"))
}
fn tag<T: Class>(c: &mut ClassBuilder<'_>) {
    c.property(
        JsSymbol::to_string_tag(),
        JsString::from(T::NAME),
        Attribute::CONFIGURABLE,
    );
}
impl Class for Keyword {
    const NAME: &'static str = "CSSKeywordValue";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self(keyword(required(args, 0)?, cx)?))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag::<Self>(c);
        let get = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let o = receiver::<Self>(this)?;
                Ok(o.downcast_ref::<Self>().unwrap().0.clone().into())
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let o = receiver::<Self>(this)?;
                let s = keyword(required(args, 0)?, cx)?;
                o.downcast_mut::<Self>().unwrap().0 = s;
                Ok(JsValue::undefined())
            }),
        )
        .length(1)
        .build();
        c.accessor(js_string!("value"), Some(get), Some(set), ACCESS);
        Ok(())
    }
}

fn escape(s: JsString, cx: &mut Context) -> JsResult<JsValue> {
    crate::css::escape(&JsValue::undefined(), &[s.into()], cx)
}
pub(in crate::events) fn serialize(v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if let Some(value) = numeric::numeric_text(v, cx)? {
        return Ok(value);
    }
    if let Some(o) = v.as_object() {
        if let Some(k) = o.downcast_ref::<Keyword>() {
            return escape(k.0.clone(), cx);
        }
        if let Some(style) = o.downcast_ref::<Style>() {
            return Ok(JsString::from(style.1.as_str()).into());
        }
        if let Some(parts) = segments::target(v, cx) {
            return segments::serialize(&parts, cx);
        }
    }
    Err(invalid("Expected CSSStyleValue"))
}

struct Property {
    name: String,
    shorthand: bool,
}
impl Property {
    fn resolve(mut name: String, cx: &Context) -> JsResult<Self> {
        if !active(cx) {
            return Err(invalid("CSS parser unavailable"));
        }
        if !name.starts_with("--") {
            name.make_ascii_lowercase();
        }
        if name.starts_with("--") {
            return Ok(Self {
                name,
                shorthand: false,
            });
        }
        let reg = cx.get_data::<Registry>().unwrap();
        let cached = reg.shorthands.borrow().get(&name).copied();
        let shorthand = if let Some(known) = cached {
            known
        } else {
            let flag = request(json!({"op":"typedProperty","property":name}))?
                .as_bool()
                .ok_or_else(|| invalid("Invalid CSS property"))?;
            reg.shorthands.borrow_mut().insert(name.clone(), flag);
            flag
        };
        Ok(Self { name, shorthand })
    }
    fn list(&self) -> bool {
        !self.shorthand
            && matches!(
                self.name.as_str(),
                "transition-property"
                    | "transition-duration"
                    | "transition-delay"
                    | "transition-timing-function"
                    | "transition-behavior"
                    | "animation-name"
                    | "animation-duration"
                    | "animation-delay"
                    | "animation-direction"
                    | "animation-fill-mode"
                    | "animation-iteration-count"
                    | "animation-play-state"
                    | "animation-timing-function"
                    | "animation-timeline"
                    | "background-image"
                    | "background-position-x"
                    | "background-position-y"
                    | "background-size"
                    | "background-repeat"
                    | "background-attachment"
                    | "background-origin"
                    | "background-clip"
                    | "mask-image"
                    | "mask-size"
                    | "mask-repeat"
                    | "mask-position"
                    | "mask-origin"
                    | "mask-clip"
                    | "box-shadow"
                    | "text-shadow"
                    | "will-change"
            )
    }
    fn validate(&self, text: &str) -> JsResult<String> {
        if text.trim().is_empty() {
            return Err(invalid("Empty CSS value"));
        }
        let reply = request(
            json!({"op":"frameValue","css":"","property":self.name,"value":text,"important":false}),
        )?;
        reply[1]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| invalid("Invalid CSS value"))
    }
    fn values(&self, text: &str, cx: &mut Context) -> JsResult<Vec<JsValue>> {
        let text = text.trim();
        if self.name.starts_with("--") || segments::has_var(text) {
            return Ok(vec![segments::parse(text, cx)?.into()]);
        }
        if self.list() {
            let mut p = Parser::new(text);
            let items = p
                .parse_comma_separated(|p| {
                    let start = p.position();
                    while p.next().is_ok() {}
                    Ok::<_, cssparser::ParseError<()>>(p.slice_from(start).trim())
                })
                .map_err(|_| invalid("Invalid CSS list"))?;
            items.into_iter().map(|item| self.value(item, cx)).collect()
        } else {
            Ok(vec![self.value(text, cx)?])
        }
    }
    fn value(&self, text: &str, cx: &mut Context) -> JsResult<JsValue> {
        if !self.shorthand {
            if let Some(n) = numeric::style_number(text, cx) {
                return Ok(n.into());
            }
            let mut p = Parser::new(text);
            if let Ok(Token::Ident(s)) = p.next().cloned()
                && p.is_exhausted()
            {
                return Ok(Keyword::from_data(Keyword(JsString::from(s.as_ref())), cx)?.into());
            }
        }
        // Unsupported structured values are bound to the original property.
        Ok(Style::from_data(Style(self.name.clone(), text.to_owned()), cx)?.into())
    }
}

pub(in crate::events) fn parse(args: &[JsValue], all: bool, cx: &mut Context) -> JsResult<JsValue> {
    let key = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
    let input = required(args, 1)?.to_string(cx)?.to_std_string_lossy();
    let prop = Property::resolve(key, cx)?;
    let canonical = prop.validate(&input)?;
    // Preserve the input tree before Stylo sorts and simplifies calc terms.
    let text = if prop.name.starts_with("--") || segments::has_var(&input) || input.contains('(') {
        &input
    } else {
        &canonical
    };
    let values = prop.values(text, cx)?;
    if all {
        Ok(JsArray::from_iter(values, cx).into())
    } else {
        values
            .into_iter()
            .next()
            .ok_or_else(|| invalid("No CSS value"))
    }
}
