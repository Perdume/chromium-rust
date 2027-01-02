// Convert JS keyframes to private renderer rules. Only serialize values
// accepted by the same single-property parser used for CSSKeyframeRule.
use super::*;
use boa_engine::builtins::object::OrdinaryObject;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

fn items(obj: &JsObject, cx: &mut Context) -> JsResult<Vec<JsValue>> {
    let len = JsArray::from_object(obj.clone())?.length(cx)?;
    if len > 1024 {
        return Err(invalid("Too many keyframes"));
    }
    (0..len as u32).map(|i| obj.get(i, cx)).collect()
}

fn entries(obj: &JsObject, cx: &mut Context) -> JsResult<Vec<(String, JsValue)>> {
    let mut fields = vec![];
    for key in obj.own_property_keys(cx)? {
        let value = JsValue::from(key.clone());
        if !value.is_string()
            || !OrdinaryObject::property_is_enumerable(
                &obj.clone().into(),
                std::slice::from_ref(&value),
                cx,
            )?
            .to_boolean()
        {
            continue;
        }
        let name = value.to_string(cx)?.to_std_string_lossy();
        if name == "offset" || name == "composite" {
            continue;
        }
        let property = match name.as_str() {
            "easing" => "animation-timing-function".into(),
            "cssOffset" => "offset".into(),
            "cssFloat" => "float".into(),
            _ => {
                let Some(name) = dom::cssom::property_name(&name) else {
                    continue;
                };
                name
            }
        };
        fields.push((property, obj.get(key, cx)?));
    }
    Ok(fields)
}
fn declaration(key: &str, value: &JsValue, cx: &mut Context) -> JsResult<String> {
    if !dom::cssom::active(cx) {
        return Err(exception::create("NotSupportedError", cx)?);
    }
    let value = value.to_string(cx)?.to_std_string_lossy();
    let css = dom::cssom::request(
        json!({"op":"set","keyframe":true,"css":"","property":key,"value":value,"important":false}),
    )?;
    Ok(css.as_str().unwrap_or_default().to_owned())
}

pub(super) fn frames(value: &JsValue, cx: &mut Context) -> JsResult<String> {
    let Some(source) = value.as_object() else {
        if value.is_null_or_undefined() {
            return Ok(String::new());
        }
        return Err(invalid("Expected keyframes"));
    };
    let mut rows: Vec<(Option<f64>, String)> = vec![];
    if source.is_array() {
        for frame in items(&source, cx)? {
            let obj = frame
                .as_object()
                .ok_or_else(|| invalid("Expected keyframe object"))?;
            let offset = obj.get(js_string!("offset"), cx)?;
            let offset = if offset.is_null_or_undefined() {
                None
            } else {
                Some(offset.to_number(cx)?)
            };
            let mut css = String::new();
            for (key, value) in entries(&obj, cx)? {
                css.push_str(&declaration(&key, &value, cx)?)
            }
            rows.push((offset, css));
        }
    } else {
        for (key, value) in entries(&source, cx)? {
            let vals = if let Some(arr) = value.as_object().filter(|o| o.is_array()) {
                items(&arr, cx)?
            } else {
                vec![value]
            };
            let n = vals.len();
            for (i, value) in vals.into_iter().enumerate() {
                let offset = if n < 2 { 1. } else { i as f64 / (n - 1) as f64 };
                rows.push((Some(offset), declaration(&key, &value, cx)?));
            }
        }
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let n = rows.len();
    if n > 1 && rows[0].0.is_none() {
        rows[0].0 = Some(0.);
    }
    rows[n - 1].0.get_or_insert(1.);
    let mut start = 0;
    for i in 0..n {
        let Some(end) = rows[i].0 else { continue };
        let from = rows[start].0.unwrap();
        if !(0.0..=1.).contains(&end) || end < from {
            return Err(invalid("Invalid keyframe offset"));
        }
        for (j, row) in rows[start..i].iter_mut().enumerate() {
            row.0 = Some(from + (end - from) * j as f64 / (i - start) as f64);
        }
        start = i;
    }
    Ok(rows
        .into_iter()
        .map(|(t, css)| format!("{}% {{{css}}}", t.unwrap() * 100.))
        .collect())
}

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
    let css = frames(input, cx)?;
    let key = keyframes::Effect::from_data(
        keyframes::Effect {
            target: Some(node.clone()),
            animation: None,
            timing,
            css,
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

pub(super) fn attach(key: JsObject, running: bool, cx: &mut Context) -> JsResult<JsObject> {
    let (owner, timing, css) = {
        let data = key.downcast_ref::<keyframes::Effect>().unwrap();
        if data.animation.is_some() {
            return Err(invalid("Effect already associated"));
        }
        (data.target.clone(), data.timing.clone(), data.css.clone())
    };
    let model_only = css.is_empty() || owner.is_none();
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let name = format!("--cr-motion-{}", NEXT.fetch_add(1, Ordering::Relaxed));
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
        if e.state != "idle"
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
