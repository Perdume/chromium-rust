// CSSUnparsedValue and CSSVariableReferenceValue. Indexed members use the
// same hidden backing object as the other Web IDL collections.
use super::*;
use crate::sequence::{iter_error, sequence};
use cssparser::TokenSerializationType;

#[derive(Trace, Finalize, JsData)]
struct Parts(Vec<JsValue>);
#[derive(Trace, Finalize, JsData)]
struct Variable {
    variable: JsString,
    fallback: Option<JsObject>,
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    register::<Parts, Style>(cx)?;
    cx.register_global_class::<Variable>()
}
fn variable(v: &JsValue, cx: &mut Context) -> JsResult<JsString> {
    let s = v.to_string(cx)?;
    if !s.to_std_string_lossy().starts_with("--") {
        return Err(invalid("Invalid custom property name"));
    }
    Ok(s)
}
impl Class for Variable {
    const NAME: &'static str = "CSSVariableReferenceValue";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let variable = variable(required(args, 0)?, cx)?;
        let fallback = if let Some(v) = args.get(1).filter(|v| !v.is_null_or_undefined()) {
            target(v, cx).ok_or_else(|| invalid("Invalid fallback"))?;
            v.as_object()
        } else {
            None
        };
        Ok(Self { variable, fallback })
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag::<Self>(c);
        let get = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = receiver::<Self>(this)?;
                Ok(obj.downcast_ref::<Self>().unwrap().variable.clone().into())
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let obj = receiver::<Self>(this)?;
                let v = variable(required(args, 0)?, cx)?;
                obj.downcast_mut::<Self>().unwrap().variable = v;
                Ok(JsValue::undefined())
            }),
        )
        .length(1)
        .build();
        let fallback = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = receiver::<Self>(this)?;
                Ok(nullable(
                    obj.downcast_ref::<Self>().unwrap().fallback.clone(),
                ))
            }),
        )
        .build();
        c.accessor(js_string!("variable"), Some(get), Some(set), ACCESS);
        c.accessor(js_string!("fallback"), Some(fallback), None, ACCESS);
        Ok(())
    }
}
fn segment(v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if v.as_object().is_some_and(|o| o.is::<Variable>()) {
        Ok(v.clone())
    } else {
        Ok(v.to_string(cx)?.into())
    }
}
impl Indexed for Parts {
    fn index(o: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        o.downcast_ref::<Self>().unwrap().0.get(i).cloned()
    }
    fn keys(o: &JsObject) -> (usize, Vec<JsString>) {
        (o.downcast_ref::<Self>().unwrap().0.len(), vec![])
    }
    fn writable_index(_: &JsObject) -> bool {
        true
    }
    fn put(o: &JsObject, i: usize, v: &JsValue, cx: &mut Context) -> JsResult<bool> {
        let s = segment(v, cx)?;
        let mut data = o.downcast_mut::<Self>().unwrap();
        let parts = &mut data.0;
        if i > parts.len() {
            return Err(JsNativeError::range()
                .with_message("Non-contiguous index")
                .into());
        }
        if i == parts.len() {
            parts.push(s)
        } else {
            parts[i] = s
        }
        Ok(true)
    }
}
fn wrap(data: Parts, cx: &mut Context) -> JsResult<JsObject> {
    indexed::wrap::<Parts>(Parts::from_data(data, cx)?, cx)
}
pub(super) fn target(v: &JsValue, cx: &mut Context) -> Option<JsObject> {
    indexed::target::<Parts>(v, cx).ok()
}
impl Class for Parts {
    const NAME: &'static str = "CSSUnparsedValue";
    const LENGTH: usize = 1;
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let v = required(args, 0)?;
        let iter = v
            .as_object()
            .ok_or_else(iter_error)?
            .get(JsSymbol::iterator(), cx)?;
        Ok(Self(sequence(v, &iter, cx, segment)?))
    }
    fn construct(new_target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsObject> {
        if new_target.is_undefined() {
            return Err(invalid("Expected new CSSUnparsedValue"));
        }
        wrap(Self::data_constructor(new_target, args, cx)?, cx)
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag::<Self>(c);
        let length = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let obj = indexed::target::<Self>(this, cx)?;
                Ok(obj.downcast_ref::<Self>().unwrap().0.len().into())
            }),
        )
        .build();
        c.accessor(js_string!("length"), Some(length), None, ACCESS);
        let array = c.context().intrinsics().constructors().array().prototype();
        for name in ["entries", "keys", "values", "forEach"] {
            let method = array.get(JsString::from(name), c.context())?;
            if name == "values" {
                c.property(JsSymbol::iterator(), method.clone(), Self::ATTRIBUTES);
            }
            c.property(JsString::from(name), method, Attribute::all());
        }
        Ok(())
    }
}
pub(super) fn has_var(text: &str) -> bool {
    text.as_bytes()
        .windows(4)
        .any(|w| w.eq_ignore_ascii_case(b"var("))
}

pub(super) fn parse(text: &str, cx: &mut Context) -> JsResult<JsObject> {
    split(&mut Parser::new(text), 0, cx)
}
fn split(p: &mut Parser<'_>, depth: usize, cx: &mut Context) -> JsResult<JsObject> {
    if depth > 32 {
        return Err(invalid("Too many nested CSS fallbacks"));
    }
    let mut out = Vec::new();
    let mut start = p.position();
    while !p.is_exhausted() {
        let before = p.position();
        let Ok(token) = p.next_including_whitespace_and_comments() else {
            break;
        };
        if !matches!(token,Token::Function(f) if f.eq_ignore_ascii_case("var")) {
            continue;
        }
        let prefix = p.slice(start..before);
        if !prefix.is_empty() {
            out.push(JsString::from(prefix).into());
        }
        let value = p
            .parse_nested_block(|inside| {
                let variable = JsString::from(inside.expect_ident_cloned()?.as_ref());
                let fallback = if inside.try_parse(|p| p.expect_comma()).is_ok() {
                    Some(
                        split(inside, depth + 1, cx)
                            .map_err(cssparser::ParseError::<JsError>::custom)?,
                    )
                } else {
                    None
                };
                Ok(Variable { variable, fallback })
            })
            .map_err(|_| invalid("Invalid CSS variable"))?;
        out.push(Variable::from_data(value, cx)?.into());
        start = p.position();
    }
    // Advance past any nested block still pending in the tokenizer.
    let _ = p.next_including_whitespace_and_comments();
    let rest = p.slice_from(start);
    if !rest.is_empty() {
        out.push(JsString::from(rest).into())
    }
    wrap(Parts(out), cx)
}

// Insert a separator only where adjacent tokens would otherwise merge.
#[derive(Default)]
struct Output {
    text: String,
    last: Option<TokenSerializationType>,
    steps: usize,
    stack: Vec<JsObject>,
}
impl Output {
    fn push(&mut self, s: &str) -> JsResult<()> {
        if s.len() + self.text.len() > 1_000_000 {
            return Err(invalid("CSS value too large"));
        }
        let mut p = Parser::new(s);
        let mut start = p.position();
        while let Ok(tok) = p.next_including_whitespace_and_comments() {
            if !matches!(tok, Token::Comment(_)) {
                let kind = tok.serialization_type();
                if self
                    .last
                    .is_some_and(|k| k.needs_separator_when_before(kind))
                {
                    self.text.push_str("/**/")
                }
                self.text.push_str(p.slice_from(start));
                self.last = Some(kind);
            }
            start = p.position();
        }
        self.text.push_str(p.slice_from(start));
        Ok(())
    }
    fn append(&mut self, o: &JsObject, cx: &mut Context) -> JsResult<bool> {
        if self.stack.contains(o) {
            return Ok(false);
        }
        if self.stack.len() >= 64 {
            return Err(invalid("CSS fallback too deep"));
        }
        self.stack.push(o.clone());
        let parts = o.downcast_ref::<Parts>().unwrap();
        for v in &parts.0 {
            self.steps += 1;
            if self.steps > 65536 {
                return Err(invalid("Too many CSS segments"));
            }
            if let Some(s) = v.as_string() {
                self.push(&s.to_std_string_lossy())?;
            } else {
                let obj = receiver::<Variable>(v)?;
                let var = obj.downcast_ref::<Variable>().unwrap();
                let name = escape(var.variable.clone(), cx)?
                    .to_string(cx)?
                    .to_std_string_lossy();
                self.push(&format!("var({name}"))?;
                if let Some(f) = &var.fallback {
                    self.push(",")?;
                    let next = indexed::target::<Parts>(&f.clone().into(), cx)?;
                    if !self.append(&next, cx)? {
                        return Ok(false);
                    }
                }
                self.push(")")?;
            }
        }
        self.stack.pop();
        Ok(true)
    }
}
pub(super) fn serialize(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let mut out = Output::default();
    if !out.append(o, cx)? {
        out.text.clear()
    }
    Ok(JsString::from(out.text).into())
}
