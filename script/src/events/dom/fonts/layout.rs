// The host owns the computed styles. Feed only requests for rendered text
// through the same FontFaceSet selection and fetch code used by Canvas.
use super::*;
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct Layout {
    enabled: bool,
    faces: Vec<Value>,
    candidates: Vec<Value>,
}

impl Layout {
    pub(crate) fn request(&mut self, input: &Value, cx: &mut Context) -> JsResult<()> {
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
            for item in usage {
                let query = Request {
                    names: vec![item[0].as_str().unwrap_or_default().into()],
                    width: item[1].as_i64().unwrap_or(400) as i16,
                    slope: item[2].as_i64().unwrap_or(0) as i16,
                    weight: item[3].as_i64().unwrap_or(1600) as i16,
                };
                for face in matches(&set, &query, item[4].as_str().unwrap_or_default()) {
                    start(&face, cx)?;
                }
            }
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
