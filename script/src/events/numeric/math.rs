// Blink CSSMathValue subclasses and CSSNumericArray. The operands are
// references, so mutating CSSUnitValue.value is visible on the next read.
use super::*;
use Op::*;
use boa_gc::Gc;
use dimension::Dimension;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Op {
    Sum,
    Product,
    Min,
    Max,
    Clamp,
    Negate,
    Invert,
}

impl Op {
    fn name(self) -> &'static str {
        match self {
            Sum => "sum",
            Product => "product",
            Min => "min",
            Max => "max",
            Clamp => "clamp",
            Negate => "negate",
            Invert => "invert",
        }
    }
    const fn arity(self) -> usize {
        match self {
            Clamp => 3,
            Negate | Invert => 1,
            _ => 0,
        }
    }
}
#[derive(Trace, Finalize, JsData)]
struct Math;
#[derive(Trace, Finalize, JsData)]
struct NumericArray(u32);
#[derive(Trace, Finalize)]
pub(super) struct Expr {
    #[unsafe_ignore_trace]
    pub op: Op,
    pub args: Vec<JsObject>,
    array: Option<JsObject>,
    #[unsafe_ignore_trace]
    dimension: Dimension,
    depth: usize,
    size: usize,
}

impl Class for NumericArray {
    const NAME: &'static str = "CSSNumericArray";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        let array = c.context().intrinsics().constructors().array().prototype();
        for name in ["entries", "keys", "values", "forEach"] {
            let method = array.get(JsString::from(name), c.context())?;
            if name == "values" {
                c.property(JsSymbol::iterator(), method.clone(), Self::ATTRIBUTES);
            }
            c.property(JsString::from(name), method, Attribute::all());
        }
        let length = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let obj = this
                    .as_object()
                    .ok_or_else(|| invalid("Expected CSSNumericArray"))?;
                let data = obj
                    .downcast_ref::<NumericArray>()
                    .ok_or_else(|| invalid("Expected CSSNumericArray"))?;
                Ok(data.0.into())
            }),
        )
        .build();
        c.accessor(js_string!("length"), Some(length), None, ACCESS);
        Ok(())
    }
}
impl Class for Math {
    const NAME: &'static str = "CSSMathValue";
    const ATTRIBUTES: Attribute = Style::ATTRIBUTES;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        let get = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                let expr = this
                    .as_object()
                    .as_ref()
                    .and_then(expression)
                    .ok_or_else(|| invalid("Expected CSSMathValue"))?;
                Ok(JsString::from(expr.op.name()).into())
            }),
        )
        .build();
        c.accessor(js_string!("operator"), Some(get), None, ACCESS);
        Ok(())
    }
}

fn init_fields(c: &mut ClassBuilder<'_>, name: &str, op: Op) -> JsResult<()> {
    c.property(
        JsSymbol::to_string_tag(),
        JsString::from(name),
        Attribute::CONFIGURABLE,
    );
    let fields: &[&str] = match op {
        Clamp => &["lower", "value", "upper"],
        Negate | Invert => &["value"],
        _ => &["values"],
    };
    for (i, &field) in fields.iter().enumerate() {
        let get = FunctionObjectBuilder::new(
            c.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, _| {
                let expr = this
                    .as_object()
                    .as_ref()
                    .and_then(expression)
                    .filter(|e| e.op == op)
                    .ok_or_else(|| invalid("Incorrect CSS math receiver"))?;
                Ok(expr.array.as_ref().unwrap_or(&expr.args[i]).clone().into())
            }),
        )
        .build();
        c.accessor(JsString::from(field), Some(get), None, ACCESS);
    }
    Ok(())
}

macro_rules! classes {
    ($($kind:ident => $class:ident),+) => {
        $(
            #[derive(Trace,Finalize,JsData)]
            struct $class(Gc<Expr>);
            impl Class for $class {
                const NAME:&'static str=stringify!($class);
                const ATTRIBUTES:Attribute=Style::ATTRIBUTES;
                const LENGTH:usize=Op::$kind.arity();
                fn data_constructor(_:&JsValue,args:&[JsValue],cx:&mut Context)->JsResult<Self>{
                    if args.len()<Self::LENGTH{return Err(invalid("Missing CSS math operand"))}
                    let args=if Self::LENGTH==0{args}else{&args[..Self::LENGTH]};
                    let values=operands(args,cx)?;
                    Ok(Self(Expr::new(Op::$kind,values,cx)?))
                }
                fn init(c:&mut ClassBuilder<'_>)->JsResult<()>{init_fields(c,Self::NAME,Op::$kind)}
            }
        )+
        pub(super) fn expression(obj:&JsObject)->Option<Gc<Expr>> {
            $(if let Some(value)=obj.downcast_ref::<$class>(){return Some(value.0.clone())})+
            None
        }
        pub(super) fn build(op:Op,args:Vec<JsObject>,cx:&mut Context)->JsResult<JsObject>{
            let data=Expr::new(op,args,cx)?;
            match op {$(Op::$kind=>$class::from_data($class(data),cx)),+}
        }
        pub(super) fn install(cx:&mut Context)->JsResult<()>{
            cx.register_global_class::<NumericArray>()?;
            register::<Math,Numeric>(cx)?;
            $(register::<$class,Math>(cx)?;)+
            Ok(())
        }
    }
}
classes!(Sum=>CSSMathSum,Product=>CSSMathProduct,Min=>CSSMathMin,Max=>CSSMathMax,Clamp=>CSSMathClamp,Negate=>CSSMathNegate,Invert=>CSSMathInvert);

pub(super) fn dimension(o: &JsObject) -> Dimension {
    if let Some(u) = o.downcast_ref::<Unit>() {
        Dimension::unit(u.name)
    } else {
        expression(o).unwrap().dimension
    }
}
impl Expr {
    fn new(op: Op, args: Vec<JsObject>, cx: &mut Context) -> JsResult<Gc<Self>> {
        if args.is_empty() {
            return Err(exception::create("SyntaxError", cx)?);
        }
        let mut dim = dimension(&args[0]);
        let mut size = 1;
        let mut depth = 1;
        for (i, a) in args.iter().enumerate() {
            if let Some(child) = expression(a) {
                size += child.size;
                depth = depth.max(child.depth + 1);
            } else {
                size += 1;
            }
            // Bound expanded work, including repeated references to a shared subtree.
            if size > 65536 || depth > 64 {
                return Err(JsNativeError::range()
                    .with_message("CSS calculation too large")
                    .into());
            }
            if i > 0 {
                dim = dim
                    .combine(dimension(a), op == Product)
                    .ok_or_else(|| invalid("Incompatible CSS types"))?;
            }
        }
        if op == Invert {
            dim = dim.invert();
        }
        let array = if op.arity() == 0 {
            let array = NumericArray::from_data(NumericArray(args.len() as u32), cx)?;
            for (i, a) in args.iter().enumerate() {
                array.define_property_or_throw(
                    i,
                    PropertyDescriptor::builder()
                        .value(a.clone())
                        .enumerable(true)
                        .writable(false)
                        .configurable(false),
                    cx,
                )?;
            }
            Some(array)
        } else {
            None
        };
        Ok(Gc::new(Self {
            op,
            args,
            dimension: dim,
            array,
            depth,
            size,
        }))
    }
}
pub(super) fn numeric(v: &JsValue) -> Option<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Unit>() || expression(o).is_some())
}
pub(super) fn checked(v: &JsValue) -> JsResult<JsObject> {
    numeric(v).ok_or_else(|| invalid("Expected CSSNumericValue"))
}
pub(super) fn boxed(value: f64, name: &'static str, cx: &mut Context) -> JsResult<JsObject> {
    if !value.is_finite() {
        return Err(invalid("Nonfinite CSS result"));
    }
    Unit::from_data(Unit { value, name }, cx)
}
pub(super) fn operands(args: &[JsValue], cx: &mut Context) -> JsResult<Vec<JsObject>> {
    args.iter()
        .map(|a| match numeric(a) {
            Some(o) => Ok(o),
            None => boxed(number(a, cx)?, "number", cx),
        })
        .collect()
}
pub(super) fn equals(a: &JsObject, b: &JsObject) -> bool {
    if JsObject::equals(a, b) {
        return true;
    }
    if let Some(u) = a.downcast_ref::<Unit>() {
        return b
            .downcast_ref::<Unit>()
            .is_some_and(|v| v.name == u.name && v.value == u.value);
    }
    let (Some(x), Some(y)) = (expression(a), expression(b)) else {
        return false;
    };
    x.op == y.op
        && x.args.len() == y.args.len()
        && x.args.iter().zip(&y.args).all(|(a, b)| equals(a, b))
}

pub(super) fn serialize(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let mut s = String::new();
    write(obj, &mut s, false, false, cx)?;
    Ok(JsString::from(s).into())
}
fn write(
    obj: &JsObject,
    s: &mut String,
    nested: bool,
    bare: bool,
    cx: &mut Context,
) -> JsResult<()> {
    if let Some(u) = obj.downcast_ref::<Unit>() {
        s.push_str(&JsValue::from(u.value).to_string(cx)?.to_std_string_lossy());
        s.push_str(match u.name {
            "number" => "",
            "percent" => "%",
            unit => unit,
        });
        return Ok(());
    }
    let e = expression(obj).unwrap();
    let call = matches!(e.op, Min | Max | Clamp);
    if call {
        s.push_str(e.op.name());
        s.push('(');
    } else if !bare {
        s.push_str(if nested { "(" } else { "calc(" });
    }
    match e.op {
        Negate => s.push('-'),
        Invert => s.push_str("1 / "),
        _ => (),
    }
    for (i, a) in e.args.iter().enumerate() {
        if i > 0 {
            if let Some(child) = expression(a)
                && matches!((e.op, child.op), (Sum, Negate) | (Product, Invert))
            {
                s.push_str(if e.op == Sum { " - " } else { " / " });
                write(&child.args[0], s, true, false, cx)?;
                continue;
            }
            s.push_str(match e.op {
                Sum => " + ",
                Product => " * ",
                _ => ", ",
            });
        }
        write(a, s, true, call, cx)?;
    }
    if call || !bare {
        s.push(')');
    }
    Ok(())
}

// Only the receiver is flattened, and only when it has the same operator.
pub(super) fn arithmetic(
    obj: JsObject,
    op: Op,
    reverse: bool,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let operands = operands(args, cx)?;
    let mut values = match expression(&obj).filter(|e| e.op == op) {
        Some(e) => e.args.clone(),
        None => vec![obj],
    };
    for value in operands {
        values.push(if reverse {
            unary(if op == Product { Invert } else { Negate }, value, cx)?
        } else {
            value
        });
    }
    if let Some((n, unit)) = simplify(op, &values) {
        return Ok(boxed(n, unit, cx)?.into());
    }
    Ok(build(op, values, cx)?.into())
}
fn unary(op: Op, a: JsObject, cx: &mut Context) -> JsResult<JsObject> {
    if let Some(e) = expression(&a).filter(|e| e.op == op) {
        return Ok(e.args[0].clone());
    }
    if let Some(u) = a.downcast_ref::<Unit>() {
        if op == Negate {
            return boxed(-u.value, u.name, cx);
        }
        if u.name == "number" {
            if u.value == 0. {
                return Err(JsNativeError::range()
                    .with_message("Division by zero")
                    .into());
            }
            return boxed(1. / u.value, u.name, cx);
        }
    }
    build(op, vec![a], cx)
}
fn simplify(op: Op, values: &[JsObject]) -> Option<(f64, &'static str)> {
    let first = values[0].downcast_ref::<Unit>()?;
    let (mut n, mut unit) = (first.value, first.name);
    for obj in &values[1..] {
        let u = obj.downcast_ref::<Unit>()?;
        if op == Product {
            if unit == "number" {
                unit = u.name
            } else if u.name != "number" {
                return None;
            }
            n *= u.value;
        } else {
            if u.name != unit {
                return None;
            }
            n = match op {
                Sum => n + u.value,
                Min => n.min(u.value),
                Max => n.max(u.value),
                _ => return None,
            };
        }
    }
    Some((n, unit))
}
