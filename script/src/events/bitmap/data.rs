// ImageData::ValidateAndCreate and the ImageDataSettings dictionary.
use super::*;
use boa_engine::{
    builtins::typed_array::TypedArrayKind as Kind,
    object::builtins::{JsArrayBuffer, JsTypedArray},
};

#[derive(Trace, Finalize, JsData)]
pub(in crate::events) struct ImageData {
    pub width: u32,
    pub height: u32,
    view: JsObject,
    format: String,
    color: String,
}

fn backing(view: &JsTypedArray, cx: &mut Context) -> JsResult<JsArrayBuffer> {
    let buffer = JsArrayBuffer::from_object(
        view.buffer(cx)?
            .as_object()
            .ok_or_else(|| invalid("Expected ArrayBuffer"))?,
    )?;
    if !buffer.borrow().data().is_fixed_len() {
        return Err(invalid("Expected fixed-length ArrayBuffer"));
    }
    Ok(buffer)
}

impl ImageData {
    fn raw(&self, cx: &mut Context) -> JsResult<Vec<u8>> {
        let view = JsTypedArray::from_object(self.view.clone())?;
        let buf = backing(&view, cx)?;
        let offset = view.byte_offset(cx)?;
        let len = view.byte_length(cx)?;
        let Some(store) = buf.data() else {
            return Err(event::exception("InvalidStateError", cx)?);
        };
        Ok(store[offset..offset + len].to_vec())
    }
    pub fn pixels(&self, cx: &mut Context) -> JsResult<RgbaImage> {
        let bytes = self.raw(cx)?;
        let channel = |x: f32| (x * 255.).round_ties_even().clamp(0., 255.) as u8;
        let rgba = match self.format.as_str() {
            "rgba-float16" => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| channel(float16::F16::from_bits(u16::from_ne_bytes(*c)).to_f32()))
                .collect(),
            "rgba-float32" => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| channel(f32::from_ne_bytes(*c)))
                .collect(),
            _ => bytes,
        };
        RgbaImage::from_raw(self.width, self.height, rgba)
            .ok_or_else(|| invalid("Invalid image size"))
    }
    pub fn duplicate(&self, cx: &mut Context) -> JsResult<JsObject> {
        let Ok(raw) = self.raw(cx) else {
            return Err(event::exception("DataCloneError", cx)?);
        };
        let buf = crate::blob::array_buffer(&raw, cx)?;
        let kind = JsTypedArray::from_object(self.view.clone())?
            .kind()
            .unwrap();
        let view = crate::blob::typed_constructor(kind, cx).construct(&[buf.into()], None, cx)?;
        Self::from_data(
            Self {
                width: self.width,
                height: self.height,
                format: self.format.clone(),
                color: self.color.clone(),
                view,
            },
            cx,
        )
    }
    pub fn rgba(image: RgbaImage, cx: &mut Context) -> JsResult<JsObject> {
        let buf = crate::blob::array_buffer(image.as_raw(), cx)?;
        let view = crate::blob::typed_constructor(Kind::Uint8Clamped, cx).construct(
            &[buf.into()],
            None,
            cx,
        )?;
        Self::from_data(
            Self {
                width: image.width(),
                height: image.height(),
                view,
                format: "rgba-unorm8".into(),
                color: "srgb".into(),
            },
            cx,
        )
    }
}

impl Class for ImageData {
    const NAME: &'static str = "ImageData";
    const LENGTH: usize = 2;
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        required(args, 1)?;
        let view = args[0]
            .as_object()
            .and_then(|obj| JsTypedArray::from_object(obj).ok())
            .filter(|v| {
                matches!(
                    v.kind(),
                    Some(Kind::Uint8Clamped | Kind::Float16 | Kind::Float32)
                )
            });
        let first = usize::from(view.is_some());
        let width = args[first].to_u32(cx)?;
        let height = if first == 1 && args.get_or_undefined(2).is_undefined() {
            None
        } else {
            Some(args[first + 1].to_u32(cx)?)
        };
        let dict = dictionary(args.get_or_undefined(first + 2))?;
        let color = choice(&dict, "colorSpace", &["srgb", "display-p3"], cx)?;
        let format = choice(
            &dict,
            "pixelFormat",
            &["rgba-unorm8", "rgba-float16", "rgba-float32"],
            cx,
        )?;
        let (kind, unit) = match format.as_str() {
            "rgba-float16" => (Kind::Float16, 2),
            "rgba-float32" => (Kind::Float32, 4),
            _ => (Kind::Uint8Clamped, 1),
        };
        if width == 0
            || width > i32::MAX as u32
            || height.is_some_and(|h| {
                h == 0
                    || h > i32::MAX as u32
                    || h.checked_mul(width)
                        .and_then(|p| p.checked_mul(4))
                        .is_none()
            })
        {
            return Err(event::exception("IndexSizeError", cx)?);
        }
        let height = if let Some(ta) = &view {
            backing(ta, cx)?;
            let len = ta.length(cx)?;
            if ta.kind() != Some(kind) || len == 0 || !len.is_multiple_of(4) {
                return Err(event::exception("InvalidStateError", cx)?);
            }
            let row = 4 * width as usize;
            if !len.is_multiple_of(row) || height.is_some_and(|h| h as usize != len / row) {
                return Err(event::exception("IndexSizeError", cx)?);
            }
            (len / row) as u32
        } else {
            height.unwrap()
        };
        let len = width as usize * height as usize * 4;
        if !pixels::fits(width, height) || len * unit > pixels::MAX_BYTES {
            return Err(JsNativeError::range()
                .with_message("ImageData exceeds the image budget")
                .into());
        }
        let view = if let Some(ta) = view {
            ta.into()
        } else {
            crate::blob::typed_constructor(kind, cx).construct(&[len.into()], None, cx)?
        };
        Ok(Self {
            width,
            height,
            view,
            format,
            color,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        properties::<Self>(
            class,
            &["width", "height", "data", "colorSpace", "pixelFormat"],
            |data, key| match key {
                "width" => data.width.into(),
                "height" => data.height.into(),
                "data" => data.view.clone().into(),
                "colorSpace" => JsString::from(data.color.as_str()).into(),
                _ => JsString::from(data.format.as_str()).into(),
            },
        );
        Ok(())
    }
}
