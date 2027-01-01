use super::*;

#[derive(JsData, Trace, Finalize)]
struct Strategy<const BYTES: bool>(f64);

impl<const B: bool> Class for Strategy<B> {
    const NAME: &'static str = if B {
        "ByteLengthQueuingStrategy"
    } else {
        "CountQueuingStrategy"
    };
    const LENGTH: usize = 1;
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let high = option(args.get_or_undefined(0), "highWaterMark", cx)?;
        if high.is_undefined() {
            return Err(bad().into());
        }
        Ok(Self(high.to_number(cx)?))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "highWaterMark",
            NativeFunction::from_copy_closure(|this, _, _| {
                let obj = this.as_object().ok_or_else(bad)?;
                Ok(obj.downcast_ref::<Self>().ok_or_else(bad)?.0.into())
            }),
        );
        let size = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|_, args, cx| {
                if B {
                    args.get_or_undefined(0)
                        .to_object(cx)?
                        .get(js_string!("byteLength"), cx)
                } else {
                    Ok(1.into())
                }
            }),
        )
        .name(js_string!("size"))
        .length(usize::from(B))
        .build();
        get(
            class,
            "size",
            NativeFunction::from_copy_closure_with_captures(
                |this, _, f: &JsFunction, _| {
                    if !this.as_object().is_some_and(|o| o.is::<Self>()) {
                        return Err(bad().into());
                    }
                    Ok(f.clone().into())
                },
                size,
            ),
        );
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Strategy<false>>()?;
    cx.register_global_class::<Strategy<true>>()
}
