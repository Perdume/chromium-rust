// Blink css/cssom/{css_numeric_value,css_unit_value}.cc and css_unit_values.idl.
// This covers single numeric tokens. Compound CSSMathValue trees are separate.
use super::*;
use boa_engine::JsSymbol;
use cssparser::{Parser, Token};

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
struct Style;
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
    if let Some(o) = v.as_object()
        && let Some(u) = o.downcast_ref::<Unit>()
    {
        return match u.name {
            "number" | "ms" => Ok(u.value),
            "s" => Ok(u.value * 1000.),
            _ => Err(invalid("Expected a CSS time or number")),
        };
    }
    v.to_number(cx)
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
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let obj = receiver(this)?;
                let u = obj.downcast_ref::<Unit>().unwrap();
                let suffix = match u.name {
                    "number" => "",
                    "percent" => "%",
                    other => other,
                };
                let n = JsValue::from(u.value).to_string(cx)?.to_std_string_lossy();
                Ok(JsString::from(format!("{n}{suffix}")).into())
            }),
        );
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
                let Some(u) = parse(&text) else {
                    return Err(exception::create("SyntaxError", cx)?);
                };
                Ok(Unit::from_data(u, cx)?.into())
            }),
        );
        c.method(
            js_string!("type"),
            0,
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let obj = receiver(this)?;
                let name = obj.downcast_ref::<Unit>().unwrap().name;
                let mut out = ObjectInitializer::new(cx);
                if name != "number" {
                    let dimension = match canonical(name).0 {
                        "percent" => "percent",
                        "deg" => "angle",
                        "ms" => "time",
                        "hz" => "frequency",
                        "dppx" => "resolution",
                        "fr" => "flex",
                        _ => "length",
                    };
                    out.property(JsString::from(dimension), 1, Attribute::all());
                }
                Ok(out.build().into())
            }),
        );
        c.method(
            js_string!("equals"),
            0,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let obj = receiver(this)?;
                // Web IDL converts every argument before testing equality. A
                // conversion can run JS that changes this or another operand.
                enum Operand {
                    Unit(JsObject),
                    Number(f64),
                }
                let mut values = Vec::with_capacity(args.len());
                for value in args {
                    if let Some(other) = value.as_object().filter(|o| o.is::<Unit>()) {
                        values.push(Operand::Unit(other));
                    } else {
                        values.push(Operand::Number(number(value, cx)?));
                    }
                }
                let u = obj.downcast_ref::<Unit>().unwrap();
                Ok(values
                    .iter()
                    .all(|v| match v {
                        Operand::Unit(o) => {
                            let other = o.downcast_ref::<Unit>().unwrap();
                            u.name == other.name && u.value == other.value
                        }
                        Operand::Number(n) => u.name == "number" && u.value == *n,
                    })
                    .into())
            }),
        );
        c.method(
            js_string!("to"),
            1,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let obj = receiver(this)?;
                let name = name_arg(required(args, 0)?, cx)?;
                let u = obj.downcast_ref::<Unit>().unwrap();
                let (from, a) = canonical(u.name);
                let (to, b) = canonical(name);
                if from != to {
                    return Err(invalid("Incompatible units"));
                }
                let value = u.value * (a / b);
                if !value.is_finite() {
                    return Err(invalid("CSS conversion overflow"));
                }
                Ok(Unit::from_data(Unit { value, name }, cx)?.into())
            }),
        );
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

fn register<T: Class, B: Class>(cx: &mut Context) -> JsResult<()> {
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
