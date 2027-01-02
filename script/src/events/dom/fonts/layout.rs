// The host owns the computed styles. Feed only requests for rendered text
// through the same FontFaceSet selection and fetch code used by Canvas.
use super::*;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    io::{self, Write},
};

#[derive(Clone)]
pub(crate) struct Host {
    pub nodes: Rc<RefCell<Vec<JsObject>>>,
    pub fonts: Rc<RefCell<Layout>>,
}

// FontFaceSetDocument::ready and FireDoneEventIfPossible both force a
// style/layout update. Send only DOM state and new fonts, never dequeue
// outstanding fetches, transfer Canvas frames, or pump the JS event loop.
pub(super) fn flush(cx: &mut Context) -> JsResult<()> {
    measure(None, None, cx).map(|_| ())
}

// Geometry getters use the same synchronous, non-reentrant layout update.
// The cache applies to one identical snapshot in the current turn only.
pub(in crate::events::dom) fn measure(
    element: Option<&JsObject>,
    range: Option<&[super::super::range::GeometryPart]>,
    cx: &mut Context,
) -> JsResult<Value> {
    query(element, range, None, cx)
}

// Playback commands use the same validated node slots as a measurement,
// but must always reach the host even if the DOM snapshot is identical.
pub(in crate::events) fn effect_query(
    element: &JsObject,
    command: Option<Value>,
    cx: &mut Context,
) -> JsResult<Value> {
    query(Some(element), None, command, cx)
}

fn query(
    element: Option<&JsObject>,
    range: Option<&[super::super::range::GeometryPart]>,
    command: Option<Value>,
    cx: &mut Context,
) -> JsResult<Value> {
    if element.is_some_and(|e| shadow::including_root(e) != registry(cx).doc) {
        return Ok(Value::Null);
    }
    let Some(host) = cx.get_data::<Host>().cloned() else {
        return Ok(Value::Null);
    };
    let (Ok(mut slots), Ok(mut layout)) =
        (host.nodes.try_borrow_mut(), host.fonts.try_borrow_mut())
    else {
        // A snapshot or parser update is already in progress.
        return Ok(Value::Null);
    };
    let set = set::refresh(cx)?;
    if element.is_none()
        && set.downcast_ref::<Set>().unwrap().items.is_empty()
        && layout.faces.is_empty()
        && layout.candidates.is_empty()
    {
        return Ok(Value::Null);
    }
    let doc = registry(cx).doc.clone();
    let nodes = super::super::bridge::snapshot(&doc, &mut slots, cx, true)?;
    let mut output =
        json!({"fontLayout":true,"nodes":nodes,"virtualUs":crate::timers::virtual_elapsed(cx)});
    if let Some(range) = range {
        #[allow(clippy::mutable_key_type)] // JsObject keys use identity.
        let ids = slots
            .iter()
            .enumerate()
            .map(|(i, o)| (o, i))
            .collect::<std::collections::HashMap<_, _>>();
        let parts = range
            .iter()
            .filter_map(|part| {
                let slot = ids.get(&part.0)?;
                Some(if let Some([i, start, end]) = part.1 {
                    json!([slot, i, start, end])
                } else {
                    json!([slot])
                })
            })
            .collect();
        output["measureRange"] = Value::Array(parts);
    } else if let Some(element) = element {
        let Some(id) = slots.iter().position(|o| o == element) else {
            return Ok(Value::Null);
        };
        output["measure"] = json!(id);
    }
    let writing = command.is_some();
    if let Some(cmd) = command {
        output["effectControl"] = cmd;
        super::super::cssom::invalidate(cx);
        layout.last_query = None;
    }
    let files = layout.snapshot(&mut output, cx)?;
    let frame = serde_json::to_vec(&output).map_err(|_| invalid("Invalid font layout frame"))?;
    if frame.len() > 8_000_000 {
        return Err(invalid("Font layout frame too large"));
    }
    if let Some((prior, answer)) = &layout.last_query
        && *prior == frame
        && files.is_empty()
    {
        return Ok(answer.clone());
    }
    {
        let mut out = io::stdout().lock();
        write_frame(&mut out, &frame, &files).map_err(|_| invalid("Font layout write failed"))?;
    }
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|_| invalid("Font layout read failed"))?;
    let mut reply: Value =
        serde_json::from_str(&line).map_err(|_| invalid("Invalid layout reply"))?;
    let result = if element.is_some() {
        reply["box"].take()
    } else {
        Value::Null
    };
    let usage = if element.is_some() {
        &reply["usage"]
    } else {
        &reply
    };
    let usage = usage
        .as_array()
        .ok_or_else(|| invalid("Invalid layout usage"))?;
    if !writing {
        layout.last_query = Some((frame, result.clone()));
    }
    drop(slots);
    drop(layout);
    load_used(&set, usage, cx)?;
    Ok(result)
}

pub(crate) fn write_frame(
    out: &mut impl Write,
    frame: &[u8],
    files: &[Rc<File>],
) -> io::Result<()> {
    out.write_all(frame)?;
    out.write_all(b"\n")?;
    for file in files {
        out.write_all(&file.bytes)?;
    }
    out.flush()
}

fn load_used(set: &JsObject, usage: &[Value], cx: &mut Context) -> JsResult<()> {
    for item in usage {
        let query = Request {
            names: vec![item[0].as_str().unwrap_or_default().into()],
            width: item[1].as_i64().unwrap_or(400) as i16,
            slope: item[2].as_i64().unwrap_or(0) as i16,
            weight: item[3].as_i64().unwrap_or(1600) as i16,
        };
        for face in matches(set, &query, item[4].as_str().unwrap_or_default()) {
            start(&face, cx)?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Layout {
    enabled: bool,
    last_query: Option<(Vec<u8>, Value)>,
    faces: Vec<Value>,
    candidates: Vec<Value>,
}

impl Layout {
    pub(crate) fn request(&mut self, input: &Value, cx: &mut Context) -> JsResult<()> {
        self.last_query = None;
        self.enabled |= input["layoutFonts"] == true;
        if self.enabled
            && let Some(sheets) = input.get("fontSheets")
        {
            set::external(sheets, cx)?;
        }
        if self.enabled
            && let Some(usage) = input["fontUsage"].as_array()
        {
            let set = set::refresh(cx)?;
            load_used(&set, usage, cx)?;
        }
        Ok(())
    }

    // A changed face list replaces the previous list in CSS source order.
    // Only new files follow the JSON line, with exact byte lengths. An ID
    // belongs to one FontFace and its immutable decoded sfnt for its lifetime.
    pub(crate) fn snapshot(
        &mut self,
        output: &mut Value,
        cx: &mut Context,
    ) -> JsResult<Vec<Rc<File>>> {
        let mut files = Vec::new();
        if !self.enabled {
            return Ok(files);
        }
        let set = set::refresh(cx)?;
        let mut faces = Vec::new();
        let mut candidates = Vec::new();
        let mut remaining = 16_000_000usize;
        for obj in &set.downcast_ref::<Set>().unwrap().items {
            let face = obj.downcast_ref::<Face>().unwrap();
            if face.family.is_empty() || face.family.len() > 512 {
                continue;
            }
            let d = &face.descriptors;
            let ranges = d.range();
            if ranges.is_empty() || ranges.len() > 256 {
                continue;
            }
            if face.status() == "unloaded" && candidates.len() < 64 {
                candidates.push(json!([
                    face.id,
                    face.family,
                    d.axes.weight,
                    d.axes.width,
                    d.get("style"),
                    d.get("unicodeRange")
                ]));
            }
            let Some(file) = &face.file else { continue };
            if faces.len() >= 64 || file.bytes.len() > remaining {
                continue;
            }
            remaining -= file.bytes.len();
            let ranges: Vec<_> = ranges.iter().map(|r| [r.start, r.end]).collect();
            // Fontique registers one static instance per face. Keep the
            // lower endpoint here even though matching uses the full range.
            let style = match d.get("style") {
                "normal" | "auto" => "normal".to_owned(),
                "italic" => "italic".to_owned(),
                _ => format!("oblique {}deg", f32::from(d.axes.slope[0]) / 4.),
            };
            faces.push(json!({"id":face.id,"family":face.family,
                "weight": f32::from(d.axes.weight[0])/4.,
                "stretch":format!("{}%", f32::from(d.axes.width[0])/4.),
                "style":style,"ranges":ranges,"size":file.bytes.len()}));
            if !self.faces.iter().any(|v| v["id"] == face.id) {
                files.push(file.clone());
            }
        }
        if self.faces != faces {
            output["fontFaces"] = json!(faces);
            self.faces = faces;
        }
        if self.candidates != candidates {
            output["fontCandidates"] = json!(candidates.iter().map(|v| &v[1]).collect::<Vec<_>>());
            self.candidates = candidates;
        }
        Ok(files)
    }
}
