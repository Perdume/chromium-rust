// Convert JS keyframes to private renderer rules. Only serialize values
// accepted by the same single-property parser used for CSSKeyframeRule.
use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

pub(in crate::events) fn animate(
    node: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let input = required(args, 0)?;
    if !dom::cssom::active(cx) {
        return Err(exception::create("NotSupportedError", cx)?);
    }
    let options = args.get_or_undefined(1);
    let timing = timing::Timing::default().parse(options, cx)?;
    let label = if let Some(o) = options.as_object() {
        let v = o.get(js_string!("id"), cx)?;
        if v.is_undefined() {
            js_string!()
        } else {
            v.to_string(cx)?
        }
    } else {
        js_string!()
    };
    let (composite, iteration_composite) = keyframes::options(options, cx)?;
    let frames = frames::Frames::parse(input, cx)?;
    let key = keyframes::Effect::from_data(
        keyframes::Effect {
            target: Some(node.clone()),
            animation: None,
            timing,
            frames,
            composite,
            iteration_composite,
        },
        cx,
    )?;
    let item = attach(key, true, cx)?;
    item.downcast_mut::<Target>()
        .unwrap()
        .effect
        .as_mut()
        .unwrap()
        .label = label;
    Ok(item.into())
}

pub(super) fn declaration_for(name: &str, t: &timing::Timing) -> JsResult<String> {
    let duration = t.duration.unwrap_or_default();
    if !duration.is_finite() || t.start != 0. || t.end_delay != 0. {
        return Err(invalid("Unsupported painted effect timing"));
    }
    let count = if t.count.is_infinite() {
        "infinite".to_owned()
    } else {
        t.count.to_string()
    };
    Ok(format!(
        "{name} {duration}ms {} {}ms {count} {} {}",
        t.easing,
        t.delay,
        t.direction,
        t.fill()
    ))
}

pub(super) fn next_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("--cr-motion-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub(super) fn attach(key: JsObject, running: bool, cx: &mut Context) -> JsResult<JsObject> {
    let (owner, timing, css) = {
        let data = key.downcast_ref::<keyframes::Effect>().unwrap();
        if data.animation.is_some() {
            return Err(invalid("Effect already associated"));
        }
        (
            data.target.clone(),
            data.timing.clone(),
            data.frames.stylesheet(),
        )
    };
    let model_only = css.is_empty() || owner.is_none();
    let name = next_name();
    let item = make::<0>(&name, "", if running { "running" } else { "idle" }, cx)?;
    {
        let mut data = item.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        e.owner = owner.clone();
        e.keyframes = Some(key.clone());
        // Zero-length effects may have a delay but no renderer animation.
        e.model_only = model_only || timing.active() == 0.;
        e.end_ms = Some(timing.end()).filter(|v| v.is_finite());
        e.current_ms = running.then_some(0.);
        e.timeline_ms = playback::now(cx);
        if !model_only {
            e.program = Some((
                format!("@keyframes {name} {{{css}}}"),
                declaration_for(&name, &timing)?,
            ));
        }
        e.timing = timing;
    }
    key.downcast_mut::<keyframes::Effect>().unwrap().animation = Some(item.clone());
    if let Some(node) = owner {
        node.downcast_mut::<Target>()
            .unwrap()
            .effects
            .push(item.clone());
    }
    if running {
        notifications::begin(&item, cx);
        playback::sync(&item, None, cx)?;
    }
    Ok(item)
}

pub(in crate::events) fn project(node: &JsObject, row: &mut Value, sheet: &mut String) {
    let data = node.downcast_ref::<Target>().unwrap();
    let mut list = Vec::new();
    for obj in &data.effects {
        let item = obj.downcast_ref::<Target>().unwrap();
        let e = item.effect.as_ref().unwrap();
        if !e.null_timeline
            && e.state != "idle"
            && let Some((css, timing)) = &e.program
        {
            sheet.push_str(css);
            list.push(timing.clone());
        }
    }
    if !list.is_empty() {
        let author = row["attrs"]["style"].as_str().unwrap_or("");
        row["attrs"]["style"] = json!(format!("{author};animation:{};", list.join(",")));
    }
}
