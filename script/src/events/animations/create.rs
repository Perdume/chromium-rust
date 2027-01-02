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
    let value = value.to_string(cx)?.to_std_string_lossy();
    let css = dom::cssom::request(
        json!({"op":"set","keyframe":true,"css":"","property":key,"value":value,"important":false}),
    )?;
    Ok(css.as_str().unwrap_or_default().to_owned())
}

fn frames(value: &JsValue, cx: &mut Context) -> JsResult<String> {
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
    let option = |key: &str, cx: &mut Context| -> JsResult<JsValue> {
        if let Some(obj) = options.as_object() {
            obj.get(JsString::from(key), cx)
        } else if key == "duration" {
            Ok(options.clone())
        } else {
            Ok(JsValue::undefined())
        }
    };
    let number = |key: &str, default: f64, cx: &mut Context| -> JsResult<f64> {
        let v = option(key, cx)?;
        if v.is_undefined() || (key == "duration" && v.as_string().is_some_and(|s| s == "auto")) {
            Ok(default)
        } else {
            v.to_number(cx)
        }
    };
    let duration = number("duration", 0., cx)?;
    let delay = number("delay", 0., cx)?;
    let iterations = number("iterations", 1., cx)?;
    if !duration.is_finite()
        || duration < 0.
        || !delay.is_finite()
        || iterations.is_nan()
        || iterations < 0.
    {
        return Err(invalid("Invalid animation timing"));
    }
    let count = if iterations.is_infinite() {
        "infinite".to_string()
    } else {
        iterations.to_string()
    };
    let keyword = |key: &str, values: &[&str], cx: &mut Context| -> JsResult<String> {
        let v = option(key, cx)?;
        if v.is_undefined() {
            return Ok(values[0].to_string());
        }
        let s = v.to_string(cx)?.to_std_string_lossy();
        if values.contains(&s.as_str()) {
            Ok(s)
        } else {
            Err(invalid("Unsupported animation option"))
        }
    };
    let mut fill = keyword(
        "fill",
        &["none", "both", "forwards", "backwards", "auto"],
        cx,
    )?;
    if fill == "auto" {
        fill = "none".into()
    }
    let direction = keyword(
        "direction",
        &["normal", "reverse", "alternate", "alternate-reverse"],
        cx,
    )?;
    let easing = keyword(
        "easing",
        &[
            "linear",
            "ease",
            "ease-in",
            "ease-out",
            "ease-in-out",
            "step-start",
            "step-end",
        ],
        cx,
    )?;
    let label = option("id", cx)?;
    let label = if label.is_undefined() {
        js_string!()
    } else {
        label.to_string(cx)?
    };
    let css = frames(input, cx)?;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let name = format!("--cr-motion-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let item = make::<0>(&name, "", "running", cx)?;
    {
        let mut data = item.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        e.owner = Some(node.clone());
        e.label = label;
        e.program = Some((
            format!("@keyframes {name} {{{css}}}"),
            format!("{name} {duration}ms {easing} {delay}ms {count} {direction} {fill}"),
        ));
    }
    node.downcast_mut::<Target>()
        .unwrap()
        .effects
        .push(item.clone());
    playback::sync(&item, None, cx)?;
    Ok(item.into())
}

pub(in crate::events) fn project(node: &JsObject, row: &mut Value, sheet: &mut String) {
    let data = node.downcast_ref::<Target>().unwrap();
    let mut list = Vec::new();
    for obj in &data.effects {
        let item = obj.downcast_ref::<Target>().unwrap();
        if let Some((css, timing)) = &item.effect.as_ref().unwrap().program {
            sheet.push_str(css);
            list.push(timing.clone());
        }
    }
    if !list.is_empty() {
        let author = row["attrs"]["style"].as_str().unwrap_or("");
        row["attrs"]["style"] = json!(format!("{author};animation:{};", list.join(",")));
    }
}
