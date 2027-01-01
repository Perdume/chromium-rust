// Single-line Canvas runs. Use the same positioned glyphs for ink bounds
// and for drawing. Web fonts retain the validated bytes for the entire run.
use super::fonts::WebFont;
use super::{Style, style::Family};
use harfrust::{Buffer, Direction, Feature, Font, ShapeOptions, ShaperFont, Tag};
use skrifa::{
    outline::{DrawSettings, OutlinePen},
    prelude::*,
    raw::TableProvider,
};
use tiny_skia_path::PathBuilder;
use unicode_bidi::{BidiInfo, Level};

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Regular,
    Bold,
    Italic,
    BoldItalic,
    Serif,
    Mono,
    Korean,
    KoreanBold,
    Arabic,
}
impl Face {
    fn data(self) -> &'static [u8] {
        macro_rules! font {
            ($file:literal) => {
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fonts/",
                    $file,
                    ".ttf"
                ))
            };
        }
        match self {
            Self::Regular => font!("LiberationSans-Regular"),
            Self::Bold => font!("LiberationSans-Bold"),
            Self::Italic => font!("LiberationSans-Italic"),
            Self::BoldItalic => font!("LiberationSans-BoldItalic"),
            Self::Serif => font!("LiberationSerif-Regular"),
            Self::Mono => font!("LiberationMono-Regular"),
            Self::Korean => font!("NanumGothic-Regular"),
            Self::KoreanBold => font!("NanumGothic-Bold"),
            Self::Arabic => font!("NotoNaskhArabic"),
        }
    }
    fn primary(style: &Style) -> Self {
        match style.family() {
            Family::Sans => match (style.bold(), style.italic()) {
                (false, false) => Self::Regular,
                (true, false) => Self::Bold,
                (false, true) => Self::Italic,
                (true, true) => Self::BoldItalic,
            },
            Family::Korean => Self::korean(style),
            Family::Serif => Self::Serif,
            Family::Mono => Self::Mono,
            Family::Arabic => Self::Arabic,
        }
    }
    fn korean(style: &Style) -> Self {
        if style.bold() {
            Self::KoreanBold
        } else {
            Self::Korean
        }
    }
    fn font(self) -> FontRef<'static> {
        FontRef::new(self.data()).expect("embedded TTF")
    }
    fn shape_font(self) -> Font {
        thread_local! {static FONTS: [std::cell::OnceCell<Font>;9]=Default::default();}
        FONTS.with(|cache| {
            cache[self as usize]
                .get_or_init(|| Font::new(self.data(), 0).expect("embedded TTF"))
                .clone()
        })
    }
}

#[derive(Clone, Copy)]
enum Selected<'a> {
    Local(Face),
    Web(&'a WebFont),
}
impl PartialEq for Selected<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Local(a), Self::Local(b)) => a == b,
            (Self::Web(a), Self::Web(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}
impl<'a> Selected<'a> {
    fn font(self) -> FontRef<'a> {
        match self {
            Self::Local(f) => f.font(),
            Self::Web(f) => FontRef::new(&f.file.bytes).expect("validated web font"),
        }
    }
    fn shape_font(self) -> Font {
        match self {
            Self::Local(f) => f.shape_font(),
            Self::Web(f) => f.file.shape.clone(),
        }
    }
    fn size(self, size: f32) -> f32 {
        match self {
            Self::Local(_) => size,
            Self::Web(f) => (f.scale * size).min(1_000_000.),
        }
    }
}
// OpenTypeBaselineMetrics requests the default script's horizontal axis.
// The three entries are Roman, hanging and ideographic em-box bottom.
fn baselines(font: &FontRef, size: f32) -> Option<[Option<f32>; 3]> {
    let axis = font.base().ok()?.horiz_axis()?.ok()?;
    let tags = axis.base_tag_list()?.ok()?;
    let scripts = axis.base_script_list().ok()?;
    let default = scripts
        .base_script_records()
        .iter()
        .find(|s| s.base_script_tag() == Tag::new(b"DFLT"))?;
    let values = default
        .base_script(scripts.offset_data())
        .ok()?
        .base_values()?
        .ok()?;
    let scale = size / f32::from(font.head().ok()?.units_per_em());
    Some([b"romn", b"hang", b"ideo"].map(|tag| {
        let i = tags
            .baseline_tags()
            .iter()
            .position(|t| t.get() == Tag::new(tag))?;
        let coord = values.base_coords().get(i).ok()?.coordinate();
        Some(f32::from(coord) * scale)
    }))
}
#[derive(Default)]
pub(super) struct Heights {
    pub tables: [Option<f32>; 3],
    pub ascent: f32,
    pub descent: f32,
    pub em_ascent: f32,
    pub em_descent: f32,
}
impl Heights {
    fn new(face: Selected, size: f32) -> Self {
        let size = face.size(size);
        let font = face.font();
        let metrics = font.metrics(Size::new(size), LocationRef::default());
        let (mut ascent, mut descent) = (metrics.ascent, -metrics.descent);
        if let Selected::Web(web) = face {
            if let Some(a) = web.ascent {
                ascent = size * a;
            }
            if let Some(d) = web.descent {
                descent = size * d;
            }
        }
        let (a, d) = font
            .os2()
            .ok()
            .map(|table| {
                (
                    f32::from(table.s_typo_ascender()),
                    -f32::from(table.s_typo_descender()),
                )
            })
            .filter(|(a, d)| *a >= 0. && *d >= 0. && *a + *d > 0.)
            .unwrap_or((ascent, descent));
        // SimpleFontData normalizes OS/2 typo heights to a 1/64px em box.
        let em_ascent = if a + d > 0. {
            (a * size / (a + d) * 64.).round() / 64.
        } else {
            0.
        };
        Self {
            ascent,
            descent,
            em_ascent,
            em_descent: (size * 64.).round() / 64. - em_ascent,
            tables: baselines(&font, size).unwrap_or_default(),
        }
    }
    pub fn baseline(&self, kind: &str) -> f32 {
        match kind {
            "top" => self.em_ascent,
            "bottom" => -self.em_descent,
            "alphabetic" => self.tables[0].unwrap_or_default(),
            "hanging" => self.tables[1].unwrap_or(self.ascent * 80. / 100.),
            "ideographic" => self.tables[2].unwrap_or(-self.descent),
            "middle" => (self.em_ascent - self.em_descent) / 2.,
            _ => 0.,
        }
    }
}

#[derive(Default)]
pub(super) struct Layout {
    pub width: f32,
    pub bounds: Option<[f32; 4]>,
    pub heights: Heights,
    pub path: PathBuilder,
}
impl Layout {
    pub fn new(text: &str, style: &Style, rtl: bool, draw: bool, web: &[WebFont]) -> Option<Self> {
        let primary = Face::primary(style);
        let mut result = Self {
            heights: Heights::new(
                web.first().map_or(Selected::Local(primary), Selected::Web),
                style.size(),
            ),
            ..Default::default()
        };
        if style.size() == 0. || text.is_empty() {
            return Some(result);
        }
        let text: String = text
            .chars()
            .filter_map(|ch| match ch {
                '\0' => None,
                '\t' | '\r' | '\n' | '\u{c}' => Some(' '),
                _ => Some(ch),
            })
            .collect();
        let bidi = BidiInfo::new(&text, Some(if rtl { Level::rtl() } else { Level::ltr() }));
        let main = primary.font().charmap();
        let korean = Face::korean(style);
        let ko = korean.font().charmap();
        let arabic = Face::Arabic.font().charmap();
        let maps: Vec<_> = web
            .iter()
            .map(|w| (w, Selected::Web(w).font().charmap()))
            .collect();
        let select = |ch: char| {
            if let Some((w, _)) = maps
                .iter()
                .find(|(w, m)| w.includes(ch) && m.map(ch).is_some())
            {
                return Selected::Web(w);
            }
            Selected::Local(if main.map(ch).is_some() {
                primary
            } else if arabic.map(ch).is_some() {
                Face::Arabic
            } else if ko.map(ch).is_some() {
                korean
            } else {
                Face::Regular
            })
        };
        for para in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(para, para.range.clone());
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let s = &text[run];
                let mut spans: Vec<(Selected, usize, usize)> = vec![];
                for (i, ch) in s.char_indices() {
                    let face = select(ch);
                    if let Some((last, _, end)) = spans.last_mut()
                        && *last == face
                    {
                        *end = i + ch.len_utf8();
                    } else {
                        spans.push((face, i, i + ch.len_utf8()))
                    }
                }
                if rtl {
                    spans.reverse();
                }
                for (face, a, b) in spans {
                    result.add_run(&s[a..b], face, style, rtl, draw)?;
                }
            }
        }
        result.width.is_finite().then_some(result)
    }
    fn add_run(
        &mut self,
        s: &str,
        face: Selected,
        style: &Style,
        rtl: bool,
        draw: bool,
    ) -> Option<()> {
        let [letter, word] = style.spacing();
        let font = face.shape_font();
        let shaper = ShaperFont::new(&font);
        let mut buf = Buffer::new();
        buf.push_str(s);
        buf.set_direction(if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        buf.guess_segment_properties();
        let mut features = match face {
            Selected::Web(f) => f.features.clone(),
            Selected::Local(_) => vec![],
        };
        if style.kerning == "none" || style.kerning == "auto" && style.rendering == "optimizeSpeed"
        {
            features.push(Feature::new(Tag::new(b"kern"), 0, ..));
        }
        if letter != 0. || style.rendering == "optimizeSpeed" {
            features.push(Feature::new(Tag::new(b"liga"), 0, ..));
        }
        for tag in match style.caps {
            "small-caps" => &[b"smcp"][..],
            "all-small-caps" => &[b"smcp", b"c2sc"][..],
            "petite-caps" => &[b"pcap"][..],
            "all-petite-caps" => &[b"pcap", b"c2pc"][..],
            "unicase" => &[b"unic"][..],
            "titling-caps" => &[b"titl"][..],
            _ => &[],
        } {
            features.push(Feature::new(Tag::new(tag), 1, ..));
        }
        harfrust::shape(&shaper, &mut buf, ShapeOptions::new().features(&features)).ok()?;
        let size = face.size(style.size());
        let scale = size / f32::from(font.units_per_em());
        let font = face.font();
        let size = Size::new(size);
        let metrics = font.glyph_metrics(size, LocationRef::default());
        let outlines = font.outline_glyphs();
        let infos = buf.glyph_infos();
        for (i, (info, pos)) in infos.iter().zip(buf.glyph_positions()).enumerate() {
            let id = GlyphId::new(info.glyph_id);
            let x = self.width + pos.x_offset as f32 * scale;
            let y = pos.y_offset as f32 * scale;
            if let Some(b) = metrics.bounds(id)
                && b.x_min < b.x_max
                && b.y_min < b.y_max
            {
                let [l, t, r, b] = [x + b.x_min, -y - b.y_max, x + b.x_max, -y - b.y_min];
                self.bounds = Some(if let Some([a, c, d, e]) = self.bounds {
                    [a.min(l), c.min(t), d.max(r), e.max(b)]
                } else {
                    [l, t, r, b]
                });
                if draw && let Some(glyph) = outlines.get(id) {
                    let settings = DrawSettings::unhinted(size, LocationRef::default());
                    glyph
                        .draw(
                            settings,
                            &mut Pen {
                                path: &mut self.path,
                                x,
                                y,
                            },
                        )
                        .ok()?;
                }
            }
            self.width += pos.x_advance as f32 * scale;
            if infos
                .get(i + 1)
                .is_none_or(|next| next.cluster != info.cluster)
            {
                self.width += letter;
                if s.get(info.cluster as usize..)?.starts_with([' ', '\u{a0}']) {
                    self.width += word;
                }
            }
        }
        Some(())
    }
}
struct Pen<'a> {
    path: &'a mut PathBuilder,
    x: f32,
    y: f32,
}
impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, -self.y - y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, -self.y - y)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path
            .quad_to(self.x + a, -self.y - b, self.x + x, -self.y - y)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path.cubic_to(
            self.x + a,
            -self.y - b,
            self.x + c,
            -self.y - d,
            self.x + x,
            -self.y - y,
        )
    }
    fn close(&mut self) {
        self.path.close()
    }
}
