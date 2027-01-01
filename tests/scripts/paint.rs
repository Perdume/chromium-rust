use super::binary;
use std::{fs, io::BufReader, process::Command};

const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255; 3];
const BLUE: [u8; 3] = [0, 0, 255];
const SVG: &str = "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='120'%20height='60'%20viewBox='0%200%20120%2060'%3E%3Crect%20width='120'%20height='60'%20fill='red'/%3E%3C/svg%3E";
// A solid red 120 x 60 PNG of the same intrinsic size.
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAHgAAAA8CAIAAAAiz+n/AAAAZUlEQVR42u3QQQ0AAAgAoetfWls4H2wkoCkOKBAtGtGiRSsQLRrRokUjWjSiRYtGtGhEixaNaNGIFi0a0aIRLVo0okUjWrRoRItGtGjRiBaNaNGiES0a0aJFI1o0okWLRrRoRD+zvf8FhctmPzYAAAAASUVORK5CYII=";

fn render(name: &str, body: &str, scale: usize) -> Vec<u8> {
    let stem = std::env::temp_dir().join(format!(
        "chromium-rust-{name}-{}-{scale}",
        std::process::id()
    ));
    let html = stem.with_extension("html");
    let output = stem.with_extension("png");
    fs::write(&html,format!(r#"<!doctype html><style>body{{margin:0;background:white}}img{{display:block;position:absolute;top:0}}</style>{body}"#)).unwrap();
    let result = Command::new(binary())
        .args(["--no-script", "--file"])
        .arg(&html)
        .arg("--screenshot")
        .arg(&output)
        .args([
            "--width",
            &(scale * 640).to_string(),
            "--height",
            &(scale * 240).to_string(),
            "--device-scale-factor",
            &scale.to_string(),
        ])
        .env("PATH", "")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&output).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    fs::remove_file(html).unwrap();
    fs::remove_file(output).unwrap();
    pixels
}

#[test]
fn rounded_content_clip_preserves_the_padding_and_border() {
    let body = [SVG,PNG].iter().enumerate().map(|(i,url)| format!(
        r#"<img src="{url}" style="left:{}px;width:100px;height:100px;object-fit:cover;background:blue;padding:10px;border:10px solid lime;border-radius:50%">"#, i*160
    )).collect::<String>();
    for scale in [1, 2] {
        let pixels = render("rounded", &body, scale);
        for left in [0, 160] {
            // Three concentric circles with radii 50, 60, 70 CSS px.
            // Skip boundary samples where antialiasing changes the color.
            for y in 0..140 * scale {
                for x in 0..140 * scale {
                    let distance = |v: usize| (v as f64 + 0.5) / scale as f64 - 70.;
                    let radius = distance(x).hypot(distance(y));
                    if [50., 60., 70.].iter().any(|r| (r - radius).abs() < 1.5) {
                        continue;
                    }
                    let expected = if radius < 50. {
                        RED
                    } else if radius < 60. {
                        BLUE
                    } else if radius < 70. {
                        [0, 255, 0]
                    } else {
                        WHITE
                    };
                    let index = 4 * (y * 640 * scale + left * scale + x);
                    assert_eq!(
                        &pixels[index..index + 3],
                        expected,
                        "scale {scale} left {left} ({x}, {y}) radius {radius}"
                    );
                }
            }
        }
    }
}

#[test]
fn object_fit_and_position_at_two_pixel_ratios() {
    let mut body = String::new();
    for (i, fit) in ["none", "scale-down", "contain", "cover", "fill"]
        .iter()
        .enumerate()
    {
        for (row, url) in [SVG, PNG].iter().enumerate() {
            body.push_str(&format!(r#"<img srcset="{url} 2x" style="left:{}px;top:{}px;width:120px;height:100px;object-fit:{fit};object-position:100% 100%">"#,i*128,row*110));
        }
    }
    for scale in [1, 2] {
        let pixels = render("fit", &body, scale);
        for top in [0, 110] {
            for (col, (dx, dy)) in [(60, 70), (0, 40), (0, 40), (0, 0), (0, 0)]
                .iter()
                .copied()
                .enumerate()
            {
                for y in 0..105 {
                    for x in 0..125 {
                        let index = 4 * ((top + y) * 640 * scale * scale + (col * 128 + x) * scale);
                        // fill sizes the SVG viewport. Its viewBox still uses xMidYMid meet.
                        let visible_svg = top != 0 || col != 4 || (20..80).contains(&y);
                        let expected =
                            if visible_svg && (dx..120).contains(&x) && (dy..100).contains(&y) {
                                RED
                            } else {
                                WHITE
                            };
                        assert_eq!(
                            &pixels[index..index + 3],
                            expected,
                            "scale {scale} row {top} column {col} ({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn font_supports_selects_styles_without_scripts() {
    let body = r#"<style>
        div { width:80px; height:40px }
        @supports font-format(WoFf2) and font-tech(features-opentype) {
            .a { background:red }
        }
        @supports (not font-format(svg)) and font-tech(Variations) {
            .b { background:blue }
        }
        @supports font-tech(color-svg) or font-format("woff2") {
            div.a, div.b { background:lime }
        }
    </style><div class=a></div><div class=b></div>"#;
    for scale in [1, 2] {
        let pixels = render("font-supports", body, scale);
        for (y, expected) in [(20, RED), (60, BLUE), (100, WHITE)] {
            let at = 4 * (640 * scale * y * scale + 20 * scale);
            assert_eq!(&pixels[at..at + 3], expected, "{y} at {scale}x");
        }
    }
}

#[test]
fn font_supports_static_truetype_without_scripts() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let font = BASE64_STANDARD.encode(include_bytes!("../../script/tests/upstream/fonts/Ahem.ttf"));
    let body = format!(
        r#"<style>
        @font-face {{ font-family: Square;src:url(data:font/ttf;base64,{font}) format(truetype) }}
        div {{font:20px/24px Square,sans-serif; width:70px}}
        aside {{background:red;height:4px}}
    </style><div>ii ii</div><aside></aside>"#
    );
    for scale in [1, 2] {
        let pixels = render("static-ttf", &body, scale);
        let y = pixels
            .chunks_exact(640 * scale * 4)
            .position(|row| row[..3] == RED);
        assert_eq!(
            y,
            Some(48 * scale),
            "Ahem must wrap to two lines at {scale}x"
        );
    }
}
