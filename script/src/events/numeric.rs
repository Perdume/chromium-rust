// Blink css/cssom/{css_numeric_value,css_unit_value}.cc and css_unit_values.idl.
mod conversion;
mod dimension;
mod math;
mod parser;
use super::*;
use boa_engine::JsSymbol;
use cssparser::{Parser, Token};
use dom::cssom::typed;

const UNITS: &[&str] = &[
    "number", "percent", "em", "rem", "ex", "rex", "ch", "rch", "ic", "ric", "lh", "rlh", "cap",
    "rcap", "vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax",
    "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax",
    "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "cm", "mm", "in", "pt", "pc", "px", "q", "deg",
    "grad", "rad", "turn", "s", "ms", "hz", "khz", "dpi", "dpcm", "dppx", "x", "fr",
];

fn unit(name: &str) -> Option<&'static str> {
    if name == "%" {
        return Some("percent");
    }
    UNITS.iter().copied().find(|u| u.eq_ignore_ascii_case(name))
}

fn canonical(u: &str) -> (&str, f64) {
    match u {
        "s" => ("ms", 1000.),
        "grad" => ("deg", 0.9),
        "turn" => ("deg", 360.),
        "rad" => ("deg", 180. / std::f64::consts::PI),
        "khz" => ("hz", 1000.),
        "dpi" => ("dppx", 1. / 96.),
        "dpcm" => ("dppx", 2.54 / 96.),
        "x" => ("dppx", 1.),
        "in" => ("px", 96.),
        "cm" => ("px", 96. / 2.54),
        "mm" => ("px", 96. / 25.4),
        "q" => ("px", 96. / 101.6),
        "pc" => ("px", 16.),
        "pt" => ("px", 96. / 72.),
        _ => (u, 1.),
    }
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Style(pub String, pub String);
#[derive(Trace, Finalize, JsData)]
struct Numeric;
#[derive(Trace, Finalize, JsData)]
struct Unit {
    value: f64,
    #[unsafe_ignore_trace]
    name: &'static str,
}

fn number(v: &JsValue, cx: &mut Context) -> JsResult<f64> {
    let n = v.to_number(cx)?;
    if n.is_finite() {
        Ok(n)
    } else {
        Err(invalid("Expected a finite CSS number"))
    }
}

fn parse(text: &str) -> Option<Unit> {
    let mut p = Parser::new(text);
    p.skip_whitespace();
    let start = p.position();
    let name = match p.next().ok()? {
        Token::Number { .. } => "number",
        Token::Percentage { .. } => "percent",
        Token::Dimension { unit: u, .. } => {
            unit(u).filter(|u| !matches!(*u, "number" | "percent"))?
        }
        _ => return None,
    };
    // CSSParser stores f32. Re-read the original numeric lexeme to keep
    // double precision, including scientific notation and escaped units.
    let token = p.slice_from(start);
    let end = token
        .bytes()
        .take_while(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'))
        .count();
    let raw = token[..end].trim_end_matches(['e', 'E']);
    let value = raw.parse::<f64>().ok()?;
    (p.is_exhausted() && value.is_finite()).then_some(Unit { value, name })
}

fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Unit>())
        .ok_or_else(|| invalid("Expected CSSUnitValue"))
}

fn name_arg(v: &JsValue, cx: &mut Context) -> JsResult<&'static str> {
    unit(&v.to_string(cx)?.to_std_string_lossy()).ok_or_else(|| invalid("Invalid unit"))
}

// Animation::ConvertCSSNumberishToTime only admits numbers and times
// for a document timeline. Do not consult JS properties on branded values.
pub(super) fn milliseconds(v: &JsValue, cx: &mut Context) -> JsResult<f64> {
    if let Some(o) = math::numeric(v) {
        return match conversion::one(&o) {
            Some(("number" | "ms", n)) if n.is_finite() => Ok(n),
            _ => Err(invalid("Expected a CSS time or number")),
        };
    }
    v.to_number(cx)
}

pub(super) fn style_number(text: &str, cx: &mut Context) -> Option<JsObject> {
    parser::value(text, cx)
}
pub(super) fn numeric_text(v: &JsValue, cx: &mut Context) -> JsResult<Option<JsValue>> {
    math::numeric(v)
        .map(|o| math::serialize(&o, cx))
        .transpose()
}

impl Class for Style {
    const NAME: &'static str = "CSSStyleValue";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            js_string!("CSSStyleValue"),
            Attribute::CONFIGURABLE,
        );
        c.method(
            js_string!("toString"),
            0,
            NativeFunction::from_fn_ptr(|this, _, cx| typed::serialize(this, cx)),
        );
        for (name, all) in [("parse", false), ("parseAll", true)] {
            c.static_method(
                JsString::from(name),
                2,
                NativeFunction::from_copy_closure(move |_, args, cx| typed::parse(args, all, cx)),
            );
        }
        Ok(())
    }
}
impl Class for Numeric {
    const NAME: &'static str = "CSSNumericValue";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            js_string!("CSSNumericValue"),
            Attribute::CONFIGURABLE,
        );
        c.static_method(
            js_string!("parse"),
            1,
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let text = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                let Some(u) = parser::value(&text, cx) else {
                    return Err(exception::create("SyntaxError", cx)?);
                };
                Ok(u.into())
            }),
        );
        c.method(
            js_string!("type"),
            0,
            NativeFunction::from_fn_ptr(|this, _, cx| {
                Ok(math::dimension(&math::checked(this)?).object(cx))
            }),
        );
        c.method(
            js_string!("equals"),
            0,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let obj = math::checked(this)?;
                // Web IDL converts every argument before testing equality.
                let values = math::operands(args, cx)?;
                Ok(values.iter().all(|other| math::equals(&obj, other)).into())
            }),
        );
        for (name, sum) in [("to", false), ("toSum", true)] {
            c.method(
                JsString::from(name),
                usize::from(!sum),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    conversion::convert(&math::checked(this)?, args, sum, cx)
                }),
            );
        }
        use math::Op::*;
        for (name, op, reverse) in [
            ("add", Sum, false),
            ("sub", Sum, true),
            ("mul", Product, false),
            ("div", Product, true),
            ("min", Min, false),
            ("max", Max, false),
        ] {
            c.method(
                JsString::from(name),
                0,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    math::arithmetic(math::checked(this)?, op, reverse, args, cx)
                }),
            );
        }
        Ok(())
    }
}
impl Class for Unit {
    const NAME: &'static str = "CSSUnitValue";
    const LENGTH: usize = 2;
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let value = number(required(args, 0)?, cx)?;
        let name = name_arg(required(args, 1)?, cx)?;
        Ok(Self { value, name })
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            js_string!("CSSUnitValue"),
            Attribute::CONFIGURABLE,
        );
        let unit = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = receiver(this)?;
                Ok(JsString::from(obj.downcast_ref::<Unit>().unwrap().name).into())
            }),
        )
        .build();
        let get = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = receiver(this)?;
                Ok(obj.downcast_ref::<Unit>().unwrap().value.into())
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let obj = receiver(this)?;
                let value = number(required(args, 0)?, cx)?;
                obj.downcast_mut::<Unit>().unwrap().value = value;
                Ok(JsValue::undefined())
            }),
        )
        .length(1)
        .build();
        c.accessor(js_string!("unit"), Some(unit), None, ACCESS);
        c.accessor(js_string!("value"), Some(get), Some(set), ACCESS);
        Ok(())
    }
}

pub(super) fn register<T: Class, B: Class>(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<T>()?;
    let class = cx.get_global_class::<T>().unwrap();
    let base = cx.get_global_class::<B>().unwrap();
    class.prototype().set_prototype(Some(base.prototype()));
    class.constructor().set_prototype(Some(base.constructor()));
    Ok(())
}

pub(crate) fn install(css: &JsObject, cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Style>()?;
    register::<Numeric, Style>(cx)?;
    register::<Unit, Numeric>(cx)?;
    math::install(cx)?;
    typed::install(cx)?;
    for &name in UNITS {
        let f = NativeFunction::from_copy_closure(move |_, args, cx| {
            let value = number(required(args, 0)?, cx)?;
            Ok(Unit::from_data(Unit { value, name }, cx)?.into())
        });
        let factory = match name {
            "q" => "Q",
            "hz" => "Hz",
            "khz" => "kHz",
            other => other,
        };
        let method = FunctionObjectBuilder::new(cx.realm(), f)
            .name(JsString::from(factory))
            .length(1)
            .build();
        css.create_data_property_or_throw(JsString::from(factory), method, cx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_single_numeric_tokens_without_f32_rounding() {
        for (text, value, name) in [
            (" -1.2345678912345e-2s ", -0.012345678912345, "s"),
            ("+.25e1em", 2.5, "em"),
            ("1.25e1%", 12.5, "percent"),
            ("123456789.01234567", 123456789.01234567, "number"),
            (r"5\6d s", 5., "ms"),
            ("/* leading */2kHz", 2., "khz"),
        ] {
            let unit = parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((unit.value, unit.name), (value, name), "{text}");
        }
        for text in [
            "", "1foo", "1number", "1percent", "2%px", "1s 1s", "0 ms", "1e999s", "1px;", "3..0",
            "Infinity",
        ] {
            assert!(parse(text).is_none(), "{text}");
        }
    }
}
