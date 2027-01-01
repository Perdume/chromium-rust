// V8 Number.prototype builtins. See upstream/V8-LICENSE.
use boa_engine::{
    Context, JsArgs, JsNativeError, JsResult, JsString, JsValue, NativeFunction,
    object::FunctionObjectBuilder,
};
use chromium_number::{Format, render};
#[derive(Clone, Copy)]
enum Method {
    String,
    Fixed,
    Exponential,
    Precision,
}

impl Method {
    fn call(self, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
        let x = this
            .as_number()
            .or_else(|| {
                this.as_object()
                    .and_then(|o| o.downcast_ref::<f64>().as_deref().copied())
            })
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Number method requires a Number receiver")
            })?;
        let arg = args.get_or_undefined(0);
        // ToIntegerOrInfinity runs even for NaN or Infinity. Only precision
        // and exponential return nonfinite strings before the range check.
        let n = arg.to_number(cx)?.trunc();
        let n = if n.is_nan() { 0. } else { n };
        let format = match self {
            Self::String | Self::Precision if arg.is_undefined() => Format::Radix(10),
            Self::Precision | Self::Exponential if !x.is_finite() => Format::Radix(10),
            Self::String if (2.0..=36.).contains(&n) => Format::Radix(n as u32),
            Self::Precision if (1.0..=100.).contains(&n) => Format::Precision(n as u32),
            Self::Fixed if (0.0..=100.).contains(&n) => Format::Fixed(n as u32),
            Self::Exponential if (0.0..=100.).contains(&n) => {
                Format::Exponential((!arg.is_undefined()).then_some(n as u32))
            }
            _ => {
                return Err(JsNativeError::range()
                    .with_message(match self {
                        Self::String => "toString() radix argument must be between 2 and 36",
                        Self::Fixed => "toFixed() digits argument must be between 0 and 100",
                        Self::Exponential => "toExponential() argument must be between 0 and 100",
                        Self::Precision => "toPrecision() argument must be between 1 and 100",
                    })
                    .into());
            }
        };
        Ok(JsString::from(render(x, format)).into())
    }
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    let proto = cx.intrinsics().constructors().number().prototype();
    for (name, method) in [
        ("toString", Method::String),
        ("toFixed", Method::Fixed),
        ("toExponential", Method::Exponential),
        ("toPrecision", Method::Precision),
    ] {
        let key = JsString::from(name);
        let native =
            NativeFunction::from_copy_closure(move |this, args, cx| method.call(this, args, cx));
        let func = FunctionObjectBuilder::new(cx.realm(), native)
            .name(key.clone())
            .length(1)
            .build();
        proto.set(key, func, true, cx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
