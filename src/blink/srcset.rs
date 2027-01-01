// Rust port of Blink's html_srcset_parser.cc. See upstream/NOTICES.
#[derive(Clone, Copy, Debug)]
pub(super) struct Candidate<'a> {
    pub url: &'a str,
    pub density: f32,
    pub width: Option<i32>,
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn positive(text: &str) -> Option<i32> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i32>().ok().filter(|n| *n > 0)
}

// h is reserved for future use. It is accepted only together with w.
fn descriptors<'a>(url: &'a str, description: &str) -> Option<Candidate<'a>> {
    let (mut width, mut height, mut density) = (None, None, None);
    for token in description.split(space).filter(|s| !s.is_empty()) {
        if let Some(w) = token.strip_suffix('w')
            && width.is_none()
            && density.is_none()
        {
            width = Some(positive(w)?);
        } else if let Some(h) = token.strip_suffix('h')
            && height.is_none()
            && density.is_none()
        {
            height = Some(positive(h)?);
        } else if let Some(x) = token.strip_suffix('x')
            && width.is_none()
            && height.is_none()
            && density.is_none()
        {
            let base = x.split(['e', 'E']).next()?;
            if x.starts_with('+') || base.ends_with('.') {
                return None;
            }
            let v = x.parse::<f64>().ok()?;
            if !v.is_finite() || v < 0. {
                return None;
            }
            density = Some(v as f32);
        } else {
            return None;
        }
    }
    if height.is_some() && width.is_none() {
        return None;
    }
    Some(Candidate {
        url,
        density: density.unwrap_or(1.),
        width,
    })
}

fn parse(mut input: &str) -> Vec<Candidate<'_>> {
    let mut out = Vec::new();
    loop {
        input = input.trim_start_matches(|c| space(c) || c == ',');
        if input.is_empty() {
            break;
        }
        // A URL may contain commas, e.g. a data URL. Only trailing commas
        // count as separators until we reach descriptor whitespace.
        let (url, tail) = input.split_at(input.find(space).unwrap_or(input.len()));
        input = tail;
        let desc = if url.ends_with(',') {
            ""
        } else {
            let mut paren = false;
            let end = tail
                .find(|c| match c {
                    '(' => {
                        paren = true;
                        false
                    }
                    ')' => {
                        paren = false;
                        false
                    }
                    ',' => !paren,
                    _ => false,
                })
                .unwrap_or(tail.len());
            input = &tail[end..];
            &tail[..end]
        };
        if let Some(candidate) = descriptors(url.trim_end_matches(','), desc) {
            out.push(candidate)
        }
    }
    out
}

fn selection(images: &[Candidate<'_>], dpr: f32, matches_image_set: bool) -> usize {
    if matches_image_set {
        return images
            .iter()
            .position(|v| v.density >= dpr)
            .unwrap_or(images.len() - 1);
    }
    for (i, pair) in images.windows(2).enumerate() {
        let (a, b) = (pair[0].density, pair[1].density);
        if b >= dpr {
            return i + usize::from((dpr <= 1. && dpr > a) || dpr >= (a * b).sqrt());
        }
    }
    images.len() - 1
}

pub(super) fn best<'a>(
    src: &'a str,
    srcset: &'a str,
    size: f32,
    dpr: f32,
    available: impl Fn(&str) -> bool,
    matches_image_set: bool,
) -> Option<Candidate<'a>> {
    let mut images = parse(srcset);
    if !src.is_empty() && !images.iter().any(|c| c.width.is_some()) {
        images.push(Candidate {
            url: src,
            width: None,
            density: 1.,
        });
    }
    if images.is_empty() {
        return None;
    }
    for image in &mut images {
        if let Some(width) = image.width {
            image.density = width as f32 / size;
        }
    }
    // Stable sort preserves the first candidate of each equal density.
    images.sort_by(|a, b| a.density.total_cmp(&b.density));
    images.dedup_by(|a, b| a.density == b.density);
    let winner = selection(&images, dpr, matches_image_set);
    // AvoidDownloadIfHigherDensityResourceIsInCache searches from the
    // highest density down, only considering candidates above the winner.
    if let Some(image) = images[winner + 1..].iter().rev().find(|c| available(c.url)) {
        return Some(*image);
    }
    Some(images[winner])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chromium_srcset_tables() {
        type Row = (f32, f32, String, String, String, serde_json::Value, i32);
        for (input, mode, count) in [
            (include_str!("../../tests/upstream/srcset.json"), true, 82),
            (include_str!("../../tests/upstream/legacy.json"), false, 2),
        ] {
            let rows: Vec<Row> = serde_json::from_str(input).unwrap();
            assert_eq!(rows.len(), count);
            for (dpr, size, src, srcset, url, density, width) in rows {
                let candidate =
                    best(&src, &srcset, size, dpr, |_| false, mode).unwrap_or(Candidate {
                        url: "",
                        density: 1.,
                        width: None,
                    });
                let density = if density == "Infinity" {
                    f32::INFINITY
                } else {
                    density.as_f64().unwrap() as f32
                };
                assert_eq!(
                    (
                        candidate.url,
                        candidate.density,
                        candidate.width.unwrap_or(-1)
                    ),
                    (url.as_str(), density, width),
                    "{srcset}"
                );
            }
        }
    }
}
