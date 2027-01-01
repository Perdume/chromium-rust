// Document-local CSSFontSelector / StyleEngine font updates. See upstream/NOTICES.
use super::{Result, Value, json};
use blitz_dom::BaseDocument;
use parley::fontique::{
    Blob, Collection, FamilyId, FontInfo, FontInfoOverride, FontStyle, FontWeight, FontWidth,
    SourceId, UnicodeRangeSet,
};
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
    sync::Arc,
};
use style::invalidation::element::restyle_hints::RestyleHint;
use style::values::computed::font::{FontStyle as Slope, SingleFontFamily};

#[derive(serde::Deserialize)]
struct Face {
    id: u64,
    family: String,
    weight: f32,
    stretch: String,
    style: String,
    ranges: Vec<[u32; 2]>,
    size: usize,
}

#[derive(Default)]
struct Invalidation(bool);

impl Invalidation {
    fn mark(&mut self) {
        self.0 = true;
    }
    fn take(&mut self, root: bool, view: bool) -> (bool, bool) {
        let update = std::mem::take(&mut self.0);
        (update && root, update && view)
    }
}

pub(crate) struct DocumentFonts {
    collection: Collection,
    files: BTreeMap<u64, Blob<u8>>,
    registered: Vec<(FamilyId, FontInfo)>,
    candidates: HashSet<String>,
    usage: Value,
    invalidation: Invalidation,
}

impl DocumentFonts {
    pub(crate) fn new(collection: Collection) -> Self {
        Self {
            collection,
            files: Default::default(),
            registered: vec![],
            candidates: Default::default(),
            usage: Value::Null,
            invalidation: Default::default(),
        }
    }

    // Fontique unregisters *all* entries with matching attributes. Preserve
    // other sources sharing an attribute tuple, including local fallbacks.
    fn remove_faces(&mut self) {
        let ours: HashSet<SourceId> = self
            .registered
            .iter()
            .map(|(_, info)| info.source().id())
            .collect();
        for (id, face) in self.registered.drain(..) {
            let Some(family) = self.collection.family(id) else {
                continue;
            };
            if !family
                .fonts()
                .iter()
                .any(|f| f.source().id() == face.source().id())
            {
                continue;
            }
            let attrs = |f: &FontInfo| (f.width(), f.style(), f.weight());
            let (width, style, weight) = attrs(&face);
            self.collection.unregister_font(id, width, style, weight);
            for font in family
                .fonts()
                .iter()
                .rev()
                .filter(|f| !ours.contains(&f.source().id()) && attrs(f) == attrs(&face))
            {
                if let Some(data) = font.load(None) {
                    self.collection.register_fonts(
                        data,
                        Some(FontInfoOverride {
                            family_name: Some(family.name()),
                            width: Some(width),
                            style: Some(style),
                            weight: Some(weight),
                            unicode_range: font.unicode_range(),
                            ..Default::default()
                        }),
                    );
                }
            }
        }
    }

    // Validate a complete replacement before mutating the live collection.
    pub(super) fn apply(&mut self, data: &mut Value, reader: &mut impl Read) -> Result<bool> {
        if let Some(names) = data.get_mut("fontCandidates") {
            let names: Vec<String> = serde_json::from_value(names.take())?;
            if names.len() > 64 || names.iter().any(|s| s.len() > 512) {
                return Err("invalid font candidates".into());
            }
            self.candidates = names.into_iter().map(|s| s.to_lowercase()).collect();
            self.usage = Value::Null;
        }
        let Some(list) = data.get_mut("fontFaces") else {
            return Ok(false);
        };
        if !list.as_array().is_some_and(|v| v.len() <= 64) {
            return Err("invalid font list".into());
        }
        let faces: Vec<Face> = serde_json::from_value(list.take())?;
        let mut files = BTreeMap::new();
        let mut ready = vec![];
        let mut budget = 16_000_000usize;
        for face in faces {
            let width = FontWidth::parse_css(&face.stretch).ok_or("invalid font width")?;
            let style = FontStyle::parse_css(&face.style).ok_or("invalid font style")?;
            if face.family.is_empty()
                || face.family.len() > 512
                || !(1.0..=1000.).contains(&face.weight)
                || !width.ratio().is_finite()
                || width.ratio() < 0.
                || matches!(style,FontStyle::Oblique(Some(a)) if !(-90.0..=90.).contains(&a))
                || !(12..=4_000_000).contains(&face.size)
                || files.contains_key(&face.id)
                || !(1..=256).contains(&face.ranges.len())
                || face.ranges.iter().any(|[a, b]| a > b || *b > 0x10ffff)
            {
                return Err("invalid font descriptor".into());
            }
            budget = budget
                .checked_sub(face.size)
                .ok_or("font memory budget exceeded")?;
            let blob = if let Some(blob) = self.files.get(&face.id) {
                if blob.len() != face.size {
                    return Err("font file changed".into());
                }
                blob.clone()
            } else {
                let mut bytes = vec![0; face.size];
                reader.read_exact(&mut bytes)?;
                if !matches!(&bytes[..4], b"\x00\x01\x00\x00" | b"OTTO" | b"true") {
                    return Err("invalid single sfnt".into());
                }
                Blob::new(Arc::new(bytes))
            };
            files.insert(face.id, blob.clone());
            let ranges = UnicodeRangeSet::new(face.ranges.into_iter().map(|[a, b]| a..=b));
            ready.push((
                blob,
                face.family,
                width,
                style,
                FontWeight::new(face.weight),
                ranges,
            ));
        }
        self.remove_faces();
        // Fontique prepends new faces. Register in source order.
        for (blob, name, width, style, weight, ranges) in ready {
            // A multi-face system collection cannot be restored one face
            // at a time with this API. Leave such collisions untouched.
            if self.collection.family_by_name(&name).is_some_and(|family| {
                family.fonts().iter().any(|f| {
                    (f.width(), f.style(), f.weight()) == (width, style, weight)
                        && f.load(None).is_none_or(|b| b.as_ref().starts_with(b"ttcf"))
                })
            }) {
                continue;
            }
            for (id, fonts) in self.collection.register_fonts(
                blob,
                Some(FontInfoOverride {
                    family_name: Some(&name),
                    width: Some(width),
                    style: Some(style),
                    weight: Some(weight),
                    unicode_range: Some(&ranges),
                    ..Default::default()
                }),
            ) {
                self.registered.extend(fonts.into_iter().map(|f| (id, f)));
            }
        }
        // Removal can make a previously second-choice face eligible.
        self.usage = Value::Null;
        self.files = files;
        self.invalidation.mark();
        Ok(true)
    }

    pub(crate) fn invalidate(&mut self, doc: &mut BaseDocument) -> bool {
        if doc.has_pending_critical_resources() {
            return false;
        }
        let root = doc.try_root_element().map(|n| n.id);
        let (restyle, layout) = self.invalidation.take(root.is_some(), true);
        if restyle && let Some(node) = root.and_then(|id| doc.get_node_mut(id)) {
            node.set_restyle_hint(RestyleHint::recascade_subtree());
        }
        layout
    }

    // Defer URL loading until computed styles actually refer to a family.
    // Skip display:none subtrees and bound the text sent for range matching.
    pub(crate) fn usage(&mut self, doc: &BaseDocument) -> Option<Value> {
        if self.candidates.is_empty() || doc.has_pending_critical_resources() {
            return None;
        }
        let mut runs = BTreeMap::new();
        let mut left = 65536usize;
        let mut stack = vec![doc.try_root_element()?.id];
        'tree: while let Some(id) = stack.pop() {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            let Some(styles) = node.primary_styles() else {
                continue;
            };
            if styles.get_box().display.is_none() {
                continue;
            }
            let font = styles.get_font();
            for child in node.children.iter().filter_map(|id| doc.get_node(*id)) {
                let Some(text) = child.text_data() else {
                    stack.push(child.id);
                    continue;
                };
                if text.content.is_empty() {
                    continue;
                }
                for family in font.font_family.families.list.iter() {
                    let SingleFontFamily::FamilyName(name) = family else {
                        continue;
                    };
                    let name = name.name.as_str().to_lowercase();
                    if !self.candidates.contains(&name) {
                        continue;
                    }
                    // Blink FontSelectionValue uses two fractional bits.
                    // Stylo represents italic with a separate sentinel.
                    let slope = if font.font_style == Slope::ITALIC {
                        14.
                    } else {
                        font.font_style.oblique_degrees()
                    };
                    let key = (
                        name,
                        (font.font_width.0.to_float() * 4.) as i16,
                        (slope * 4.) as i16,
                        (font.font_weight.value() * 4.) as i16,
                    );
                    let run = runs.entry(key).or_insert_with(String::new);
                    let n = text
                        .content
                        .floor_char_boundary(left.min(text.content.len()));
                    run.push_str(&text.content[..n]);
                    left -= n;
                    if left == 0 || runs.len() == 128 {
                        break 'tree;
                    }
                }
            }
        }
        let usage = Value::Array(
            runs.into_iter()
                .map(|((name, width, slope, weight), text)| {
                    json!([name, width, slope, weight, text])
                })
                .collect(),
        );
        if self.usage == usage {
            return None;
        }
        self.usage = usage.clone();
        (!self.usage.as_array()?.is_empty()).then_some(usage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::{Page, fonts},
        script::{Mode, evaluate, pump},
    };
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    use blitz_traits::shell::Viewport;
    use parley::FontContext;

    fn page(fonts: &FontContext, css: &str) -> Page {
        Page::parse(
            &format!(
                r#"<!doctype html><style>
        body{{margin:0;color:#000;font:20px/24px Square,sans-serif}}
        div{{width:70px}}aside{{height:2px;background:red}}
        {css}</style><div>ii ii</div><aside></aside>"#
            ),
            "https://example.test/",
            fonts,
            Some(crate::network::Client::new().resources()),
            Mode::Virtual,
            Viewport::new(180, 90, 1., Default::default()),
            Default::default(),
        )
    }
    fn url() -> String {
        format!(
            "data:font/woff2;base64,{}",
            BASE64_STANDARD.encode(include_bytes!(
                "../../script/tests/woff2/Ahem-metrics.woff2"
            ))
        )
    }
    fn measure(page: &mut Page) -> (usize, usize) {
        let pixels = page.render(180, 90, 1.);
        let rows = pixels.as_chunks::<720>().0.iter();
        let y = rows
            .clone()
            .position(|row| row[..3] == [255, 0, 0])
            .unwrap();
        let ink = rows
            .take(y)
            .flat_map(|row| row.as_chunks::<4>().0.iter())
            .filter(|p| p[..3] == [0, 0, 0])
            .count();
        (y, ink)
    }
    fn run(page: &mut Page, js: &str) {
        evaluate(page, vec![json!(js)], None);
        pump(page, 0).unwrap();
        assert!(page.worker.is_some());
    }

    #[test]
    fn collection_uses_first_font_for_layout() {
        let ctx = fonts();
        for bytes in [
            &include_bytes!("../../script/tests/collections/Ahem-first.ttc")[..],
            &include_bytes!("../../script/tests/collections/Ahem-first.woff2")[..],
        ] {
            let css = format!(
                r#"@font-face{{font-family:Square;src:url(data:font/collection;base64,{}) format(collection)}}"#,
                BASE64_STANDARD.encode(bytes)
            );
            let mut p = page(&ctx, &css);
            p.resolve();
            pump(&mut p, 0).unwrap();
            let (height, ink) = measure(&mut p);
            assert_eq!(height, 48);
            assert!(ink >= 1400);
            assert_eq!(p.fonts.files.len(), 1);
            assert_eq!(
                &p.fonts.files.values().next().unwrap().as_ref()[..4],
                b"\0\x01\0\0"
            );
        }
    }

    #[test]
    fn load_rename_remove_reflow_and_isolation() {
        let ctx = fonts();
        let mut first = page(&ctx, "");
        let before = measure(&mut first);
        assert_eq!(before.0, 24);
        run(
            &mut first,
            &format!(
                "const face=new FontFace('Square','url({})'); document.fonts.add(face);face.load()",
                url()
            ),
        );
        let after = measure(&mut first);
        assert_eq!(after.0, 48, "{after:?}");
        assert!(after.1 >= 1400, "{after:?}");
        assert_eq!(measure(&mut page(&ctx, "")), before);
        run(&mut first, "face.family='Different'");
        assert_eq!(measure(&mut first), before);
        run(&mut first, "face.family='Square'");
        assert_eq!(measure(&mut first), after);
        run(&mut first, "document.fonts.delete(face)");
        assert_eq!(measure(&mut first), before);
        run(&mut first, "document.fonts.add(face)");
        assert_eq!(measure(&mut first), after);
        run(&mut first, "document.fonts.clear()");
        assert_eq!(measure(&mut first), before);
    }
    #[test]
    fn media_change_removes_and_reconnects_grouped_face() {
        let mut p = page(
            &fonts(),
            &format!(
                r#"
            @media screen and (min-width: 160px) {{
                @layer digits {{ @font-face {{font-family: Square;src:url({}) format(woff2)}} }}
            }}
        "#,
                url()
            ),
        );
        p.resolve();
        pump(&mut p, 0).unwrap();
        let wide = measure(&mut p);
        assert_eq!(wide.0, 48);
        let narrow = p.render(140, 90, 1.);
        assert!(p.fonts.files.is_empty());
        assert_eq!(
            narrow
                .as_chunks::<560>()
                .0
                .iter()
                .position(|row| row[..3] == [255, 0, 0]),
            Some(24)
        );
        p.render(180, 90, 1.);
        pump(&mut p, 0).unwrap();
        assert_eq!(measure(&mut p), wide);
    }

    #[test]
    fn computed_text_loads_only_matching_faces() {
        let mut p = page(
            &fonts(),
            &format!(
                r#"
        @font-face{{font-family:Square;src:url({});unicode-range:U+0069,U+0020}}
        @font-face{{font-family:Square;src:url({});unicode-range:U+0030-0039}}
        @font-face{{font-family:Hidden;src:url({})}}
        style{{font-family:Hidden}}
        "#,
                url(),
                url(),
                url()
            ),
        );
        p.resolve();
        pump(&mut p, 0).unwrap();
        run(
            &mut p,
            "document.title=Array.from(document.fonts,f=>f.status).join(',')",
        );
        assert_eq!(p.title, "loaded,unloaded,unloaded");
        assert_eq!(measure(&mut p).0, 48);
        run(&mut p, "document.querySelector('div').textContent='22 22'");
        p.resolve();
        pump(&mut p, 0).unwrap();
        assert_eq!(p.fonts.files.len(), 2);
        assert_eq!(measure(&mut p).0, 48);
        run(&mut p, "document.querySelector('style').remove()");
        assert!(p.fonts.files.is_empty());
    }
    #[test]
    fn deleting_web_face_restores_the_local_family() {
        let mut ctx = fonts();
        let Some(local) = ctx.collection.family_by_name("DejaVu Sans") else {
            return;
        };
        let mut p = page(&ctx, "body{font-family:'DejaVu Sans',sans-serif}");
        let before = measure(&mut p);
        run(
            &mut p,
            &format!(
                "const f=new FontFace('DejaVu Sans','url({})'); document.fonts.add(f); f.load()",
                url()
            ),
        );
        assert_eq!(measure(&mut p).0, 48);
        run(&mut p, "document.fonts.delete(f)");
        assert_eq!(measure(&mut p), before);
        let restored = p.fonts.collection.family_by_name(local.name()).unwrap();
        assert_eq!(restored.fonts().len(), local.fonts().len());
    }
    #[test]
    fn scoreboard_buttons_redraw_and_restore_the_score() {
        let mut p = Page::parse(
            include_str!("../../examples/scoreboard.html"),
            "about:blank",
            &fonts(),
            Some(crate::network::Client::new().resources()),
            Mode::Virtual,
            Viewport::new(840, 600, 1., Default::default()),
            Default::default(),
        );
        p.resolve();
        pump(&mut p, 0).unwrap();
        let initial = p.render(840, 600, 1.);
        assert_eq!(p.fonts.files.len(), 1);
        p.click(276., 402.);
        assert!(p.text().contains("망원 여우가 7점"));
        let updated = p.render(840, 600, 1.);
        let scores = 840 * 4 * 232..840 * 4 * 350;
        assert_ne!(initial[scores.clone()], updated[scores]);
        p.click(600., 485.);
        assert_eq!(initial, p.render(840, 600, 1.));
    }

    #[test]
    fn invalid_or_truncated_font_frames_are_rejected() {
        let mut fonts = DocumentFonts::new(fonts().collection);
        let face = json!({"family":"foo","id":1,"size":12,"weight":500,"style":"normal","stretch":"normal","ranges":[[0,128]]});
        for (key, value) in [
            ("size", json!(4000001)),
            ("weight", json!(0)),
            ("ranges", json!([[12, 10]])),
            ("ranges", json!([[0, 0x110000]])),
            ("stretch", json!("NaN%")),
        ] {
            let mut bad = face.clone();
            bad[key] = value;
            let mut input = &b"OTTO12345678"[..];
            assert!(
                fonts
                    .apply(&mut json!({"fontFaces":[bad]}), &mut input)
                    .is_err()
            );
            assert_eq!(input.len(), 12);
        }
        for bytes in [&b"ttcf12345678"[..], b"OTTO1"] {
            assert!(
                fonts
                    .apply(&mut json!({"fontFaces":[face]}), &mut &bytes[..])
                    .is_err()
            );
        }
        assert!(fonts.files.is_empty());
        assert!(!fonts.invalidation.0);
    }

    #[test]
    #[ignore = "requires upstream/compare-font-invalidation.sh"]
    fn font_invalidations() {
        let bytes = std::fs::read(std::env::var("BLINK_INVALIDATION_VECTORS").unwrap()).unwrap();
        assert_eq!(bytes.len(), 65536);
        let mut pending = Invalidation::default();
        for (step, flags) in bytes.into_iter().enumerate() {
            let (restyle, layout) = if flags & 1 != 0 {
                pending.mark();
                (false, false)
            } else {
                pending.take(flags & 2 != 0, flags & 4 != 0)
            };
            assert_eq!(
                (pending.0, restyle, layout),
                (flags & 8 != 0, flags & 16 != 0, flags & 32 != 0),
                "step {step}"
            );
        }
    }
}
