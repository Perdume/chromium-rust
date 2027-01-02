// Blink animation/effect_input.cc and keyframe_effect_model.cc.
// Preserve author offsets separately from computed ones. Convert getters and
// iterators before committing any change to the effect or to its target.
use super::*;
use boa_engine::builtins::object::OrdinaryObject;
use serde_json::json;
use std::cell::Cell;

#[derive(Clone, Default)]
pub(super) struct Frames(Vec<Frame>);

#[derive(Clone, Default)]
struct Frame {
    offset: Option<f64>,
    computed: f64,
    easing: String,
    composite: String,
    fields: Vec<(String, String)>,
    css: String,
}

impl Frame {
    fn with_defaults() -> Self {
        Self {
            easing: "linear".into(),
            composite: "auto".into(),
            ..Self::default()
        }
    }
    fn property(&mut self, name: &str, property: &str, value: &str) -> JsResult<()> {
        let result = dom::cssom::request(
            json!({"op":"frameValue","property":property,"value":value,"keyframe":true,"css":"","important":false}),
        )?;
        if let (Some(css), Some(text)) = (result[0].as_str(), result[1].as_str()) {
            self.fields.push((name.to_owned(), text.to_owned()));
            self.css.push_str(css);
        }
        Ok(())
    }
    fn object(&self, cx: &mut Context) -> JsValue {
        let mut out = ObjectInitializer::new(cx);
        let attr = Attribute::all();
        out.property(
            js_string!("offset"),
            self.offset.map_or_else(JsValue::null, JsValue::from),
            attr,
        )
        .property(js_string!("computedOffset"), self.computed, attr)
        .property(
            js_string!("easing"),
            JsString::from(self.easing.as_str()),
            attr,
        )
        .property(
            js_string!("composite"),
            JsString::from(self.composite.as_str()),
            attr,
        );
        for (key, value) in &self.fields {
            out.property(
                JsString::from(key.as_str()),
                JsString::from(value.as_str()),
                attr,
            );
        }
        out.build().into()
    }
}

fn string(v: &JsValue, cx: &mut Context) -> JsResult<String> {
    Ok(v.to_string(cx)?.to_std_string_lossy())
}
fn offset(v: &JsValue, cx: &mut Context) -> JsResult<Option<f64>> {
    if v.is_null_or_undefined() {
        return Ok(None);
    }
    if let Some(s) = v.as_string() {
        let value = s.to_std_string_lossy();
        if value.contains('(') && dom::cssom::active(cx) {
            let parsed = dom::cssom::request(json!({"op":"frameOffset","css":"","value":value}))?;
            return parsed
                .as_f64()
                .map(Some)
                .ok_or_else(|| invalid("Invalid keyframe offset"));
        }
    }
    let x = v.to_number(cx)?;
    if !x.is_finite() {
        return Err(invalid("Expected finite keyframe offset"));
    }
    Ok(Some(x))
}

pub(super) fn composite(v: &JsValue, frame: bool, cx: &mut Context) -> JsResult<String> {
    let text = string(v, cx)?;
    if matches!(text.as_str(), "replace" | "add" | "accumulate") || frame && text == "auto" {
        Ok(text)
    } else {
        Err(invalid("Invalid composite operation"))
    }
}

fn sequence<T>(
    v: &JsValue,
    method: &JsValue,
    cx: &mut Context,
    f: impl Fn(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<T>> {
    let count = Cell::new(0);
    crate::sequence::sequence(v, method, cx, |item, cx| {
        if count.get() >= 1024 {
            return Err(invalid("Too many keyframes"));
        }
        count.set(count.get() + 1);
        f(item, cx)
    })
}

fn values<T>(
    v: &JsValue,
    cx: &mut Context,
    f: impl Fn(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<T>> {
    if let Some(o) = v.as_object() {
        let method = o.get(JsSymbol::iterator(), cx)?;
        if !method.is_null_or_undefined() {
            return sequence(v, &method, cx, f);
        }
    }
    Ok(vec![f(v, cx)?])
}

fn properties(o: &JsObject, cx: &mut Context) -> JsResult<Vec<(String, String)>> {
    let mut keys = Vec::new();
    for key in o.own_property_keys(cx)? {
        let val = JsValue::from(key);
        let Some(s) = val.as_string() else { continue };
        if !OrdinaryObject::property_is_enumerable(
            &o.clone().into(),
            std::slice::from_ref(&val),
            cx,
        )?
        .to_boolean()
        {
            continue;
        }
        let name = s.to_std_string_lossy();
        let prop = match name.as_str() {
            "offset" | "easing" | "float" | "composite" => continue,
            "cssFloat" => "float".to_owned(),
            "cssOffset" => "offset".to_owned(),
            _ if name.starts_with("--") => name.clone(),
            _ if name.contains('-') => continue,
            _ => {
                let Some(prop) = dom::cssom::property_name(&name) else {
                    continue;
                };
                prop
            }
        };
        // Do not call a getter for an unsupported or animation-affecting
        // property. These exclusions are discrete in Stylo but not Blink.
        if matches!(
            prop.as_str(),
            "contain"
                | "direction"
                | "text-combine-upright"
                | "text-orientation"
                | "unicode-bidi"
                | "will-change"
                | "writing-mode"
                | "animation"
                | "transition"
        ) || prop.starts_with("animation-")
            || prop.starts_with("transition-")
        {
            continue;
        }
        if !dom::cssom::active(cx) {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        if dom::cssom::request(json!({"op":"frameProperty","property":prop}))? == true {
            keys.push((name, prop));
        }
    }
    keys.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    Ok(keys)
}

fn read_frame(v: &JsValue, cx: &mut Context) -> JsResult<Frame> {
    let mut frame = Frame::with_defaults();
    if v.is_null_or_undefined() {
        return Ok(frame);
    }
    let o = v
        .as_object()
        .ok_or_else(|| invalid("Expected keyframe object"))?;
    let c = o.get(js_string!("composite"), cx)?;
    if !c.is_undefined() {
        frame.composite = composite(&c, true, cx)?;
    }
    let e = o.get(js_string!("easing"), cx)?;
    if !e.is_undefined() {
        frame.easing = string(&e, cx)?;
    }
    frame.offset = offset(&o.get(js_string!("offset"), cx)?, cx)?;
    for (name, prop) in properties(&o, cx)? {
        let value = o.get(JsString::from(name.as_str()), cx)?;
        if value.as_object().is_some_and(|o| o.is_array()) {
            continue;
        }
        frame.property(&name, &prop, &string(&value, cx)?)?;
    }
    Ok(frame)
}

fn indexed(o: &JsObject, cx: &mut Context) -> JsResult<Vec<Frame>> {
    let c = o.get(js_string!("composite"), cx)?;
    let composites = if c.is_undefined() {
        vec![]
    } else {
        values(&c, cx, |v, cx| composite(v, true, cx))?
    };
    let e = o.get(js_string!("easing"), cx)?;
    let easings = if e.is_undefined() {
        vec![]
    } else {
        values(&e, cx, string)?
    };
    let offsets = values(&o.get(js_string!("offset"), cx)?, cx, offset)?;
    // Index by the initial fraction, before applying explicit author offsets.
    // Nonnegative finite f64 values have the same order as their bit patterns.
    let mut map = std::collections::BTreeMap::new();
    for (name, prop) in properties(o, cx)? {
        let list = values(&o.get(JsString::from(name.as_str()), cx)?, cx, string)?;
        let n = list.len();
        for (i, value) in list.iter().enumerate() {
            let key = if n == 1 {
                1.
            } else {
                i as f64 / (n - 1) as f64
            };
            let frame = map
                .entry(key.to_bits())
                .or_insert_with(Frame::with_defaults);
            frame.property(&name, &prop, value)?;
            if map.len() > 1024 {
                return Err(invalid("Too many keyframes"));
            }
        }
    }
    let easings = easings
        .iter()
        .map(|s| easing::parse(s).ok_or_else(|| invalid("Invalid keyframe easing")))
        .collect::<JsResult<Vec<_>>>()?;
    let mut rows: Vec<_> = map.into_values().collect();
    for (i, row) in rows.iter_mut().enumerate() {
        row.offset = offsets.get(i).copied().flatten();
        if !composites.is_empty() {
            row.composite = composites[i % composites.len()].clone();
        }
        if !easings.is_empty() {
            row.easing = easings[i % easings.len()].clone();
        }
    }
    Ok(rows)
}

// Document-timeline portion of KeyframeEffectModelBase::GetComputedOffsets.
fn distribute(rows: &mut [Frame]) -> JsResult<()> {
    let n = rows.len();
    if n == 0 {
        return Ok(());
    }
    rows[0].computed = rows[0].offset.unwrap_or(if n == 1 { 1. } else { 0. });
    if !(0.0..=1.).contains(&rows[0].computed) {
        return Err(invalid("Invalid keyframe offset"));
    }
    let mut start = 0;
    for i in 1..n {
        if i + 1 < n && rows[i].offset.is_none() {
            continue;
        }
        let end = rows[i].offset.unwrap_or(1.);
        let from = rows[start].computed;
        if !(from..=1.).contains(&end) {
            return Err(invalid("Invalid keyframe offset"));
        }
        rows[i].computed = end;
        for (j, row) in rows[start + 1..i].iter_mut().enumerate() {
            row.computed = from + (end - from) * (j + 1) as f64 / (i - start) as f64;
        }
        start = i;
    }
    Ok(())
}

impl Frames {
    pub fn parse(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        if value.is_null_or_undefined() {
            return Ok(Self::default());
        }
        let o = value
            .as_object()
            .ok_or_else(|| invalid("Expected keyframes"))?;
        let method = o.get(JsSymbol::iterator(), cx)?;
        let mut rows = if method.is_null_or_undefined() {
            indexed(&o, cx)?
        } else {
            let mut rows = sequence(value, &method, cx, read_frame)?;
            for row in &mut rows {
                row.easing =
                    easing::parse(&row.easing).ok_or_else(|| invalid("Invalid keyframe easing"))?;
            }
            rows
        };
        distribute(&mut rows)?;
        Ok(Self(rows))
    }
    // Starts and ends synthesized from underlying style are not author rows.
    pub fn from_rule(list: &serde_json::Value) -> Self {
        let mut frames: Vec<Frame> = vec![];
        for step in list.as_array().into_iter().flatten() {
            let Some(at) = step[0].as_f64() else { continue };
            if frames.last().is_none_or(|row| row.computed != at) {
                frames.push(Frame {
                    computed: at,
                    offset: Some(at),
                    ..Frame::with_defaults()
                });
            }
            let row = frames.last_mut().unwrap();
            for field in step[1].as_array().into_iter().flatten() {
                let (Some(name), Some(value)) = (field[0].as_str(), field[1].as_str()) else {
                    continue;
                };
                match name {
                    "animation-timing-function" => {
                        row.easing = value.into();
                        continue;
                    }
                    "animation-composition" => {
                        row.composite = value.into();
                        continue;
                    }
                    _ => {}
                }
                let key = match name {
                    "float" => "cssFloat".into(),
                    "offset" => "cssOffset".into(),
                    _ if name.starts_with("--") => name.to_owned(),
                    _ => {
                        let mut s = String::new();
                        let mut upper = false;
                        for c in name.chars() {
                            if c == '-' {
                                upper = true;
                                continue;
                            }
                            s.push(if upper { c.to_ascii_uppercase() } else { c });
                            upper = false;
                        }
                        s
                    }
                };
                row.fields.retain(|(k, _)| *k != key);
                row.fields.push((key, value.into()));
                cssparser::serialize_identifier(name, &mut row.css).unwrap();
                row.css.push_str(&format!(":{value};"));
            }
        }
        Self(frames)
    }
    pub fn array(&self, cx: &mut Context) -> JsValue {
        let items = self.0.iter().map(|r| r.object(cx)).collect::<Vec<_>>();
        JsArray::from_iter(items, cx).into()
    }
    pub fn stylesheet(&self) -> String {
        if self.0.iter().all(|r| r.fields.is_empty()) {
            return String::new();
        }
        let mut css = String::new();
        for row in &self.0 {
            use std::fmt::Write;
            write!(css, "{}% {{{}", row.computed * 100., row.css).unwrap();
            if row.easing != "linear" {
                write!(css, "animation-timing-function:{};", row.easing).unwrap();
            }
            css.push('}');
        }
        css
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run upstream/compare-offsets.sh with pinned Blink sources"]
    fn blink_offsets() {
        let input =
            std::fs::read_to_string(std::env::var("BLINK_OFFSET_VECTORS").unwrap()).unwrap();
        let mut count = 0;
        for line in input.lines() {
            let mut fields = line.split_whitespace();
            let n = fields.next().unwrap().parse::<usize>().unwrap();
            let values = fields
                .map(|s| s.parse::<f64>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(values.len(), 2 * n);
            let mut frames = values[..n]
                .iter()
                .map(|&x| Frame {
                    offset: (x >= 0.).then_some(x),
                    ..Frame::default()
                })
                .collect::<Vec<_>>();
            distribute(&mut frames).unwrap();
            for (row, expected) in frames.iter().zip(&values[n..]) {
                assert_eq!(row.computed, *expected, "{line}")
            }
            count += 1;
        }
        assert_eq!(count, 4424);
    }
}
