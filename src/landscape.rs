// A deterministic vector wallpaper. Generate it once so the installed app
// needs neither an asset directory nor a remote image service.
use std::fmt::Write;
use std::sync::LazyLock;

pub static LAKE: LazyLock<String> = LazyLock::new(draw);

fn draw() -> String {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 520" preserveAspectRatio="none">
<defs>
<linearGradient id="water" x2="0" y2="1">
<stop stop-color="#d1e8fa"/><stop offset=".5" stop-color="#aacdeb"/><stop offset="1" stop-color="#83afd9"/></linearGradient>
<linearGradient id="fade" x2="0" y2="1"><stop stop-color="white" stop-opacity="0"/><stop offset="1" stop-color="#f1f8ff" stop-opacity=".56"/></linearGradient>
<path id="pine" d="M0 0-3 10-1 9-6 20-3 18-9 31-5 29-12 43-8 41-14 55H14L8 41 12 43 5 29 9 31 3 18 6 20 1 9 3 10Z"/>
<path id="bird" d="M0 3Q4 2 8 7Q10 2 17 0Q10 4 9 9H7Q4 4 0 3Z" fill="#456c95"/>
</defs>
<g opacity=".82"><use href="#bird" x="1275" y="76"/><use href="#bird" x="1307" y="61"/><use href="#bird" x="1336" y="67"/></g>
<rect y="350" width="1600" height="170" fill="url(#water)"/>"##,
    );
    let mut seed = 5027_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as f32 / 65536.
    };
    // Each ridge is drawn from its distant silhouette to the shoreline.
    let ridges = [
        (
            "#c8def5",
            351,
            [
                108, 72, 143, 104, 181, 155, 227, 205, 255, 213, 230, 189, 166, 130, 162, 132, 95,
            ],
        ),
        (
            "#a8caee",
            353,
            [
                71, 112, 157, 214, 183, 229, 254, 284, 260, 249, 263, 199, 221, 169, 118, 81, 130,
            ],
        ),
        (
            "#88b2e1",
            358,
            [
                145, 171, 243, 235, 281, 242, 290, 316, 318, 301, 266, 275, 259, 212, 238, 194, 147,
            ],
        ),
        (
            "#6294ca",
            368,
            [
                173, 230, 274, 298, 305, 334, 351, 379, 390, 359, 347, 317, 297, 288, 256, 214, 202,
            ],
        ),
        (
            "#477eb2",
            393,
            [
                245, 262, 302, 337, 356, 375, 412, 424, 430, 416, 409, 392, 365, 343, 302, 272, 253,
            ],
        ),
        (
            "#295783",
            437,
            [
                252, 320, 353, 387, 417, 449, 472, 500, 516, 490, 474, 464, 451, 406, 378, 354, 320,
            ],
        ),
        (
            "#163b62",
            530,
            [
                322, 383, 443, 463, 531, 549, 580, 600, 600, 580, 580, 567, 530, 494, 462, 405, 356,
            ],
        ),
    ];
    for (layer, (color, base, heights)) in ridges.iter().enumerate() {
        let mut path = format!("M0 {base}");
        let mut trees = String::new();
        let mut jitter = 0.;
        for x in (0..1600).step_by(3) {
            let i = x / 100;
            let slope = (heights[i + 1] - heights[i]) as f32;
            jitter = jitter * 0.77 + (random() - 0.5) * (9. - layer as f32);
            let y = heights[i] + (slope * (x % 100) as f32 * 0.01 + jitter) as i32;
            write!(path, " {x} {}", y.min(*base)).unwrap();
            if layer >= 3 && y < base - 2 {
                let h = (1 << (layer - 2)) as f32 * (0.22 + random().powi(3)) * 2.8;
                write!(
                    trees,
                    r##"<use href="#pine" transform="translate({x} {}) scale({:.3})"/>"##,
                    y - h as i32,
                    h / 49.
                )
                .unwrap();
            }
        }
        write!(
            svg,
            r##"<g fill="{color}"><path d="{path}V{base}Z"/>{trees}</g>"##
        )
        .unwrap();
        if layer < 4 {
            write!(svg, r##"<path fill="url(#fade)" d="{path}V{base}Z"/>"##).unwrap();
        }
    }
    svg.push_str(r##"<g fill="#eef8ff" opacity=".65">"##);
    for _ in 0..80 {
        let y = 355. + random() * 165.;
        let dx = (y - 355.) * 1.9;
        let x = 800. + (random() - 0.5) * (460. + dx);
        write!(
            svg,
            r#"<path d="M{x:.0} {y:.0}h{:.0}l-4 1Z"/>"#,
            8. + random() * 65.
        )
        .unwrap();
    }
    svg.push_str(r##"</g><g transform="translate(907 382)"><path fill="#fff" d="M0 0V38H-18Z M3 10 14 38H3Z"/><path fill="#35597b" d="M-20 40H17L12 45H-14Z"/><path fill="#e6f4ff" d="M-15 47H13L9 49H-12ZM-10 52H0V56H-8ZM-6 59H1V60H-6Z"/></g></svg>"##);
    svg
}
