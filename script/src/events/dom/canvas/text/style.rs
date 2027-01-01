// CanvasTextDrawingStyles and the serialisation in BaseRenderingContext2D::font.
use super::*;
use cssparser::{Parser, ToCss, Token};
#[derive(Clone, Copy)]
struct Length(f32, &'static str);
impl Length {
    fn from(token: &Token) -> Option<Self> {
        let Token::Dimension { value, unit, .. } = token else {
            return None;
        };
        if !value.is_finite() {
            return None;
        }
        [
            "px", "em", "rem", "ex", "ch", "ic", "in", "cm", "mm", "q", "pt", "pc",
        ]
        .into_iter()
        .find(|s| unit.eq_ignore_ascii_case(s))
        .map(|s| Self(*value, s))
    }
    fn px(self, size: f32) -> f32 {
        self.0
            * match self.1 {
                "em" | "ic" => size,
                "rem" => 16.,
                "ex" | "ch" => size / 2.,
                "in" => 96.,
                "cm" => 96. / 2.54,
                "mm" => 96. / 25.4,
                "q" => 96. / 101.6,
                "pt" => 96. / 72.,
                "pc" => 16.,
                _ => 1.,
            }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Family {
    Sans,
    Serif,
    Mono,
    Korean,
    Arabic,
}
#[derive(Clone)]
struct Font {
    size: f32,
    weight: i16,
    slope: i16,
    names: String,
    families: Vec<String>,
    family: Family,
}
fn families(input: &mut Parser) -> Option<(String, Family, Vec<String>)> {
    let mut families = vec![];
    let mut first = None;
    let mut names = vec![];
    loop {
        let (name, css) = match input.next().ok()?.clone() {
            t @ Token::QuotedString(_) => {
                let css = t.to_css_string();
                let Token::QuotedString(name) = t else {
                    unreachable!()
                };
                (name.to_string(), css)
            }
            Token::Ident(ident) => {
                let mut words = vec![ident.to_string()];
                while let Ok(word) = input.try_parse(|p| p.expect_ident_cloned()) {
                    words.push(word.to_string());
                }
                let name = words.join(" ");
                let css = match name.to_ascii_lowercase().as_str() {
                    "inherit" | "initial" | "unset" | "default" | "revert" | "revert-layer" => {
                        return None;
                    }
                    generic @ ("sans-serif" | "serif" | "monospace" | "cursive" | "fantasy"
                    | "system-ui") => generic.to_string(),
                    _ if words.len() > 1 => {
                        Token::QuotedString(name.as_str().into()).to_css_string()
                    }
                    _ => Token::Ident(name.as_str().into()).to_css_string(),
                };
                (name, css)
            }
            _ => return None,
        };
        if first.is_none() {
            first = match name.to_ascii_lowercase().as_str() {
                "serif" | "times new roman" | "times" | "liberation serif" => Some(Family::Serif),
                "monospace" | "courier new" | "courier" | "liberation mono" => Some(Family::Mono),
                "sans-serif" | "system-ui" | "arial" | "helvetica" | "liberation sans" => {
                    Some(Family::Sans)
                }
                "nanum gothic" | "nanumgothic" | "나눔고딕" => Some(Family::Korean),
                "noto naskh arabic" => Some(Family::Arabic),
                _ => None,
            }
        }
        if !matches!(
            css.as_str(),
            "sans-serif" | "serif" | "monospace" | "cursive" | "fantasy" | "system-ui"
        ) {
            families.push(name.to_lowercase());
        }
        names.push(css);
        if input.is_exhausted() {
            break;
        }
        input.expect_comma().ok()?;
    }
    Some((names.join(", "), first.unwrap_or(Family::Sans), families))
}
use fonts::STRETCH;
fn parse(value: &str, base: f32) -> Option<(Font, &'static str, &'static str)> {
    let mut p = Parser::new(value);
    let mut weight = None;
    let mut slope = None;
    let mut caps = "normal";
    let mut stretch = "normal";
    let mut properties = 0;
    let size = loop {
        match p.next().ok()? {
            t @ Token::Dimension { .. } => break Length::from(t)?.px(base),
            Token::Percentage { unit_value, .. } => break base * unit_value,
            Token::Number { value: 0., .. } => break 0.,
            Token::Number { value, .. } if weight.is_none() && (1.0..=1000.).contains(value) => {
                weight = Some(fonts::fixed(*value))
            }
            Token::Ident(s) => match s.to_ascii_lowercase().as_str() {
                "italic" if slope.is_none() => slope = Some(fonts::ITALIC),
                "oblique" if slope.is_none() => {
                    slope = Some(p.try_parse(fonts::angle).unwrap_or(fonts::ITALIC))
                }
                "bold" | "bolder" if weight.is_none() => weight = Some(700 * 4),
                "lighter" if weight.is_none() => weight = Some(100 * 4),
                "small-caps" if caps == "normal" => caps = "small-caps",
                "normal" => {}
                "medium" => break 16.,
                s if stretch == "normal" => stretch = STRETCH.into_iter().find(|v| *v == s)?,
                _ => return None,
            },
            _ => return None,
        }
        properties += 1;
        if properties > 4 {
            return None;
        }
    };
    if !(0.0..=1_000_000.).contains(&size) {
        return None;
    }
    if p.try_parse(|p| p.expect_delim('/')).is_ok() {
        match p.next().ok()? {
            Token::Ident(s) if s.eq_ignore_ascii_case("normal") => {}
            Token::Number { value, .. } if *value >= 0. => {}
            Token::Percentage { unit_value, .. } if *unit_value >= 0. => {}
            t if Length::from(t)?.0 >= 0. => {}
            _ => return None,
        }
    }
    let (names, family, families) = families(&mut p)?;
    Some((
        Font {
            weight: weight.unwrap_or(400 * 4),
            slope: slope.unwrap_or(0),
            size,
            names,
            families,
            family,
        },
        caps,
        stretch,
    ))
}
fn inherited(canvas: &JsObject, key: &str) -> Option<String> {
    if !is_canvas(canvas) {
        return None;
    }
    let mut element = Some(canvas.clone());
    while let Some(o) = element {
        if let Some(style) = attr(&o, "style") {
            for item in style.to_std_string_lossy().rsplit(';') {
                if let Some((k, v)) = item.split_once(':')
                    && k.trim().eq_ignore_ascii_case(key)
                {
                    return Some(v.trim().to_ascii_lowercase());
                }
            }
        }
        if key == "direction"
            && let Some(dir) = attr(&o, "dir")
        {
            let value = dir.to_std_string_lossy().to_ascii_lowercase();
            if matches!(value.as_str(), "ltr" | "rtl") {
                return Some(value);
            }
        }
        element = parent(&o);
    }
    None
}
#[derive(Clone)]
pub(in crate::events::dom::canvas) struct Style {
    font: Font,
    pub(super) align: &'static str,
    pub(super) baseline: &'static str,
    direction: &'static str,
    pub(super) kerning: &'static str,
    pub(super) rendering: &'static str,
    pub(super) caps: &'static str,
    stretch: &'static str,
    letter: Length,
    word: Length,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            font: Font {
                size: 10.,
                slope: 0,
                weight: 400 * 4,
                family: Family::Sans,
                names: "sans-serif".into(),
                families: vec![],
            },
            align: "start",
            baseline: "alphabetic",
            direction: "inherit",
            kerning: "auto",
            rendering: "auto",
            caps: "normal",
            stretch: "normal",
            letter: Length(0., "px"),
            word: Length(0., "px"),
        }
    }
}
impl Style {
    pub(super) fn request(&self) -> fonts::Request {
        request(&self.font, self.stretch)
    }
    pub(super) fn size(&self) -> f32 {
        self.font.size
    }
    pub(super) fn family(&self) -> Family {
        self.font.family
    }
    pub(super) fn bold(&self) -> bool {
        self.font.weight >= 600 * 4
    }
    pub(super) fn italic(&self) -> bool {
        self.font.slope != 0
    }
    pub(super) fn spacing(&self) -> [f32; 2] {
        [self.letter, self.word].map(|l| l.px(self.size()))
    }
    pub(super) fn rtl(&self, canvas: &JsObject) -> bool {
        self.direction == "rtl"
            || self.direction == "inherit"
                && inherited(canvas, "direction").as_deref() == Some("rtl")
    }
    pub(in crate::events::dom::canvas) fn set(
        &mut self,
        key: &str,
        value: &str,
        canvas: &JsObject,
    ) {
        let assign = |slot: &mut &'static str, list: &[&'static str]| {
            if let Some(&s) = list.iter().find(|s| **s == value) {
                *slot = s
            }
        };
        match key {
            "font" => {
                let base = inherited(canvas, "font-size")
                    .and_then(|s| s.strip_suffix("px")?.parse().ok())
                    .unwrap_or(10.);
                if let Some((font, caps, stretch)) = parse(value, base) {
                    self.font = font;
                    self.caps = caps;
                    self.stretch = stretch;
                }
            }
            "direction" => assign(&mut self.direction, &["inherit", "ltr", "rtl"]),
            "textAlign" => assign(
                &mut self.align,
                &["start", "end", "left", "right", "center"],
            ),
            "textBaseline" => assign(
                &mut self.baseline,
                &[
                    "top",
                    "hanging",
                    "middle",
                    "alphabetic",
                    "ideographic",
                    "bottom",
                ],
            ),
            "fontKerning" => assign(&mut self.kerning, &["auto", "normal", "none"]),
            "textRendering" => assign(
                &mut self.rendering,
                &[
                    "auto",
                    "optimizeSpeed",
                    "optimizeLegibility",
                    "geometricPrecision",
                ],
            ),
            "fontStretch" => assign(&mut self.stretch, &STRETCH),
            "fontVariantCaps" => assign(
                &mut self.caps,
                &[
                    "normal",
                    "small-caps",
                    "all-small-caps",
                    "petite-caps",
                    "all-petite-caps",
                    "unicase",
                    "titling-caps",
                ],
            ),
            "wordSpacing" | "letterSpacing" => {
                let mut p = Parser::new(value);
                if let Some(l) = p.next().ok().and_then(Length::from)
                    && p.is_exhausted()
                    && l.px(self.size()).is_finite()
                {
                    if key == "wordSpacing" {
                        self.word = l
                    } else {
                        self.letter = l
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    pub(in crate::events::dom::canvas) fn get(&self, key: &str) -> String {
        let f = &self.font;
        match key {
            "font" => {
                let italic = if f.slope == fonts::ITALIC {
                    "italic "
                } else {
                    ""
                };
                let weight = match f.weight {
                    1600 => String::new(),
                    2800 => "bold ".into(),
                    n => format!("{} ", n / 4),
                };
                let caps = if self.caps == "small-caps" {
                    "small-caps "
                } else {
                    ""
                };
                return format!("{italic}{weight}{caps}{}px {}", f.size, f.names);
            }
            "direction" => self.direction,
            "textAlign" => self.align,
            "textBaseline" => self.baseline,
            "fontKerning" => self.kerning,
            "textRendering" => self.rendering,
            "fontStretch" => self.stretch,
            "fontVariantCaps" => self.caps,
            "wordSpacing" | "letterSpacing" => {
                let Length(n, unit) = if key == "wordSpacing" {
                    self.word
                } else {
                    self.letter
                };
                return format!("{n}{unit}");
            }
            _ => unreachable!(),
        }
        .into()
    }
}

fn request(f: &Font, stretch: &str) -> fonts::Request {
    fonts::Request {
        names: f.families.clone(),
        weight: f.weight,
        slope: f.slope,
        width: fonts::keyword_width(stretch).unwrap_or(400),
    }
}
pub(in crate::events::dom) fn query(value: &str) -> Option<fonts::Request> {
    let (font, _, stretch) = parse(value, 10.)?;
    Some(request(&font, stretch))
}
