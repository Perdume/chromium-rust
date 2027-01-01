// ImageBitmapRenderingContext::SetImage, GetImageAndResetInternal and
// transferFromImageBitmap. See upstream/NOTICES.
use super::*;
use std::rc::Rc;

#[derive(JsData, Trace, Finalize)]
pub(super) struct Renderer {
    canvas: JsObject,
    #[unsafe_ignore_trace]
    pub(super) pixels: Option<Rc<RgbaImage>>,
    opaque: bool,
    dirty: bool,
}
impl Renderer {
    pub(super) fn create(canvas: &JsObject, alpha: bool, cx: &mut Context) -> JsResult<JsObject> {
        Self::from_data(
            Self {
                canvas: canvas.clone(),
                pixels: None,
                opaque: !alpha,
                dirty: !alpha,
            },
            cx,
        )
    }
    pub(super) fn take(&mut self) -> Option<Rc<RgbaImage>> {
        let image = self.pixels.take()?;
        self.pixels = Some(Rc::new(RgbaImage::new(image.width(), image.height())));
        self.dirty = true;
        Some(image)
    }
    pub(super) fn frame(&mut self, remaining: &mut usize) -> JsResult<Option<serde_json::Value>> {
        if !self.dirty {
            return Ok(None);
        }
        // Blink forces opacity on the display layer, leaving readback intact.
        let display = if self.opaque {
            let (w, h) = (
                dimension(&self.canvas, "width"),
                dimension(&self.canvas, "height"),
            );
            self.pixels
                .as_deref()
                .cloned()
                .or_else(|| pixels::fits(w, h).then(|| RgbaImage::new(w, h)))
                .map(|mut img| {
                    for p in img.pixels_mut() {
                        for i in 0..3 {
                            p[i] = ((u16::from(p[i]) * u16::from(p[3]) + 127) / 255) as u8;
                        }
                        p[3] = 255;
                    }
                    img
                })
        } else {
            None
        };
        let frame = serialize_frame(display.as_ref().or(self.pixels.as_deref()), remaining)?;
        self.dirty = false;
        Ok(Some(frame))
    }
}
fn receiver(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Renderer>())
        .ok_or_else(|| invalid("Expected ImageBitmapRenderingContext"))
}
fn transfer(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let ctx = receiver(this)?;
    let canvas = ctx.downcast_ref::<Renderer>().unwrap().canvas.clone();
    let source = required(args, 0)?;
    let image = if source.is_null_or_undefined() {
        let (w, h) = (dimension(&canvas, "width"), dimension(&canvas, "height"));
        pixels::fits(w, h).then(|| Rc::new(RgbaImage::new(w, h)))
    } else {
        let obj = source
            .as_object()
            .ok_or_else(|| invalid("Expected ImageBitmap"))?;
        let image = obj
            .downcast_mut::<bitmap::Bitmap>()
            .ok_or_else(|| invalid("Expected ImageBitmap"))?
            .0
            .take();
        if image.is_none() {
            return Err(event::exception("InvalidStateError", cx)?);
        }
        image
    };
    {
        let mut state = ctx.downcast_mut::<Renderer>().unwrap();
        state.pixels = image;
        state.dirty = true;
    }
    offscreen::present(&canvas, cx);
    Ok(JsValue::undefined())
}
impl Class for Renderer {
    const NAME: &'static str = "ImageBitmapRenderingContext";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|v, _, _| {
                Ok(receiver(v)?
                    .downcast_ref::<Renderer>()
                    .unwrap()
                    .canvas
                    .clone()
                    .into())
            }),
        )
        .build();
        class.accessor(js_string!("canvas"), Some(getter), None, ACCESS);
        class.method(
            js_string!("transferFromImageBitmap"),
            1,
            NativeFunction::from_fn_ptr(transfer),
        );
        Ok(())
    }
}
