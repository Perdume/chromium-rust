// OffscreenCanvas, HTMLCanvasElementModule and the serializer's transfer
// steps. Window realm only. See upstream/NOTICES.
use super::*;
use boa_engine::object::builtins::JsPromise;
use std::rc::Rc;

#[derive(Trace, Finalize, Default)]
pub(in crate::events) struct Offscreen {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) context: Option<JsObject>,
    placeholder: Option<JsObject>,
    detached: bool,
    pending: bool,
}

pub(in crate::events) fn is_offscreen(o: &JsObject) -> bool {
    o.downcast_ref::<Target>()
        .is_some_and(|t| t.offscreen.is_some())
}
fn read<T>(o: &JsObject, f: impl FnOnce(&Offscreen) -> T) -> T {
    let t = o.downcast_ref::<Target>().unwrap();
    f(t.offscreen.as_ref().unwrap())
}
pub(super) fn write<T>(o: &JsObject, f: impl FnOnce(&mut Offscreen) -> T) -> T {
    let mut t = o.downcast_mut::<Target>().unwrap();
    f(t.offscreen.as_mut().unwrap())
}
fn receiver(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(is_offscreen)
        .ok_or_else(|| invalid("Expected OffscreenCanvas"))
}
pub(super) fn attached(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    if read(o, |s| s.detached) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    Ok(())
}
fn size(v: &JsValue, cx: &mut Context) -> JsResult<u32> {
    let n = v.to_number(cx)?.trunc();
    if !(0.0..=f64::from(u32::MAX)).contains(&n) {
        return Err(invalid("Invalid OffscreenCanvas dimension"));
    }
    Ok((n as u32).min(i32::MAX as u32))
}
fn create(width: u32, height: u32, placeholder: Option<JsObject>, cx: &Context) -> JsObject {
    let proto = cx.get_data::<State>().unwrap().prototypes.offscreen.clone();
    JsObject::from_proto_and_data(
        proto,
        Target {
            offscreen: Some(Box::new(Offscreen {
                width,
                height,
                placeholder,
                detached: false,
                pending: false,
                context: None,
            })),
            dom: None,
            parent: None,
            serial: 0,
            listeners: vec![],
            clicking: false,
            effect: None,
            effects: vec![],
            retired: None,
        },
    )
}
pub(in crate::events::dom) fn transfer_control(
    o: &JsObject,
    cx: &mut Context,
) -> JsResult<JsValue> {
    if !is_canvas(o) {
        return Err(invalid("Expected HTMLCanvasElement"));
    }
    if get(o, |n| n.placeholder || n.canvas_context.is_some()) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let target = create(
        dimension(o, "width"),
        dimension(o, "height"),
        Some(o.clone()),
        cx,
    );
    update(o, |n| n.placeholder = true);
    Ok(target.into())
}

// Prepare a destination without detaching the original. The graph traversal
// may invoke getters, so validate again before committing the transfer.
pub(in crate::events) fn validate(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    if read(o, |s| s.detached) {
        return Err(event::exception("DataCloneError", cx)?);
    }
    if context_object(o).is_some() {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    Ok(())
}
pub(in crate::events) fn prepare(o: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    validate(o, cx)?;
    Ok(create(0, 0, None, cx))
}
pub(in crate::events) fn commit(old: &JsObject, new: &JsObject) {
    let data = write(old, |s| {
        let data = std::mem::take(s);
        s.detached = true;
        data
    });
    write(new, |s| *s = data);
}

fn transfer_bitmap(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    attached(o, cx)?;
    let Some(ctx) = context_object(o) else {
        return Err(event::exception("InvalidStateError", cx)?);
    };
    if ctx.is::<Renderer>() {
        let Some(image) = ctx.downcast_mut::<Renderer>().unwrap().take() else {
            return Err(event::exception("UnknownError", cx)?);
        };
        present(o, cx);
        return Ok(bitmap::Bitmap::from_data(bitmap::Bitmap(Some(image)), cx)?.into());
    }
    let (w, h) = (dimension(o, "width"), dimension(o, "height"));
    if !pixels::fits(w, h) {
        return Err(event::exception("UnknownError", cx)?);
    }
    let image = {
        let mut state = ctx.downcast_mut::<Context2D>().unwrap();
        let pixels = state
            .pixels
            .take()
            .unwrap_or_else(|| state.paint.blank(w, h));
        state.dirty = true;
        pixels
    };
    present(o, cx);
    Ok(bitmap::Bitmap::from_data(bitmap::Bitmap(Some(Rc::new(image))), cx)?.into())
}

// Coalesce paints until a later task. The placeholder retains its previous
// dimensions and pixels for synchronous reads before presentation.
pub(super) fn present(o: &JsObject, cx: &mut Context) {
    if !is_offscreen(o) {
        return;
    }
    let Some(placeholder) = write(o, |s| {
        let node = s.placeholder.clone()?;
        if s.pending || s.context.is_none() {
            return None;
        }
        s.pending = true;
        Some(node)
    }) else {
        return;
    };
    let canvas = o.clone();
    crate::timers::queue_task(cx, move |cx| {
        write(&canvas, |s| s.pending = false);
        let w = dimension(&canvas, "width");
        let h = dimension(&canvas, "height");
        let frame = if pixels::fits(w, h) {
            Some(snapshot(&canvas, cx)?)
        } else {
            None
        };
        for (name, size) in [("width", w), ("height", h)] {
            if dimension(&placeholder, name) != size {
                change_attr(
                    &placeholder,
                    name.into(),
                    Some(JsString::from(size.to_string())),
                    cx,
                )?;
            }
        }
        let display = match context_object(&placeholder) {
            Some(obj) => obj,
            None => {
                let obj = make_context(&placeholder, true, cx)?;
                update(&placeholder, |n| n.canvas_context = Some(obj.clone()));
                obj
            }
        };
        let mut state = display.downcast_mut::<Context2D>().unwrap();
        state.pixels = frame;
        state.dirty = true;
        Ok(JsValue::undefined())
    });
}
fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if target.is_undefined() || args.len() < 2 {
        return Err(invalid("Expected new OffscreenCanvas(width, height)"));
    }
    let (w, h) = (size(&args[0], cx)?, size(&args[1], cx)?);
    let obj = create(w, h, None, cx);
    if let Some(proto) = target
        .as_object()
        .unwrap()
        .get(js_string!("prototype"), cx)?
        .as_object()
    {
        obj.set_prototype(Some(proto));
    }
    Ok(obj.into())
}
pub(super) fn install(host: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    let mut builder = ConstructorBuilder::new(cx, NativeFunction::from_fn_ptr(construct));
    builder.name("OffscreenCanvas").length(2).property(
        JsSymbol::to_string_tag(),
        js_string!("OffscreenCanvas"),
        Attribute::CONFIGURABLE,
    );
    for key in ["width", "height"] {
        let getter = FunctionObjectBuilder::new(
            builder.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, _| {
                Ok(dimension(&receiver(this)?, key).into())
            }),
        )
        .build();
        let setter = FunctionObjectBuilder::new(
            builder.context().realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                let obj = receiver(this)?;
                let value = size(required(args, 0)?, cx)?;
                write(&obj, |s| {
                    if key == "width" {
                        s.width = value
                    } else {
                        s.height = value
                    }
                });
                reset(&obj);
                present(&obj, cx);
                Ok(JsValue::undefined())
            }),
        )
        .length(1)
        .build();
        builder.accessor(JsString::from(key), Some(getter), Some(setter), ACCESS);
    }
    builder.method(
        NativeFunction::from_copy_closure(|t, a, cx| context(&receiver(t)?, a, cx)),
        js_string!("getContext"),
        1,
    );
    builder.method(
        NativeFunction::from_copy_closure(|t, _, cx| transfer_bitmap(&receiver(t)?, cx)),
        js_string!("transferToImageBitmap"),
        0,
    );
    builder.method(
        NativeFunction::from_copy_closure(|t, a, cx| {
            let result = receiver(t).and_then(|o| encode::convert(&o, a, cx));
            Ok(match result {
                Ok(p) => p,
                Err(e) => JsPromise::reject(e, cx)?,
            }
            .into())
        }),
        js_string!("convertToBlob"),
        0,
    );
    let class = builder.build();
    let proto = class.prototype();
    proto.set_prototype(Some(host.clone()));
    cx.register_global_property(
        js_string!("OffscreenCanvas"),
        class.constructor(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )?;
    handler(&proto, "contextlost", cx)?;
    handler(&proto, "contextrestored", cx)?;
    Ok(proto)
}
