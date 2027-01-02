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
    let item = make::<0>("", "", "idle", cx)?;
    keyframes::assign(&item, Some(key), cx)?;
    if running {
        {
            let mut data = item.downcast_mut::<Target>().unwrap();
            let e = data.effect.as_mut().unwrap();
            e.current_ms = Some(0.);
            e.timeline_ms = playback::now(cx);
            e.state = js_string!("running");
        }
        notifications::begin(&item, cx);
        playback::sync(&item, None, cx)?;
    }
    Ok(item)
}

pub(in crate::events) fn project(node: &JsObject, row: &mut Value, sheet: &mut String, now: f64) {
    let data = node.downcast_ref::<Target>().unwrap();
    let mut list = Vec::new();
    for obj in &data.effects {
        let item = obj.downcast_ref::<Target>().unwrap();
        let e = item.effect.as_ref().unwrap();
        if e.current_ms.is_some()
            && e.state != "idle"
            && let Some((css, timing)) = &e.program
        {
            if e.script_clock {
                // For variable rates and zero durations, sample the
                // effect on the script clock, using a paused interval
                // for interpolation only. Never feed its time back into JS.
                let mut time = e.current_ms.unwrap_or_default();
                if e.state == "running" && !e.null_timeline {
                    time += (now - e.timeline_ms) * e.effective_rate();
                }
                let Some((_, progress)) = e.timing.sample(time, e.effective_rate() < 0.) else {
                    continue;
                };
                list.push(format!(
                    "{} 1s linear {}s both paused",
                    e.name.to_std_string_lossy(),
                    -progress
                ));
            } else {
                list.push(timing.clone());
            }
            sheet.push_str(css);
        }
    }
    if !list.is_empty() {
        let author = row["attrs"]["style"].as_str().unwrap_or("");
        row["attrs"]["style"] = json!(format!("{author};animation:{};", list.join(",")));
    }
}
