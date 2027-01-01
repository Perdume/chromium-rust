use super::binary;
use std::{fs, io::BufReader, process::Command};

// Execute the upstream test bodies with their original WPT harness. Inline the
// harness for offline execution and replace the HTML reporter with a title.
#[test]
fn upstream_web_platform_animation_frames() {
    assert_eq!(run_wpt("animation-frames"), 14);
}
#[test]
fn upstream_cssom_view_without_iframes() {
    assert_eq!(run_wpt("cssom-view"), 9);
}
fn run_wpt(group: &str) -> usize {
    let harness = include_str!("../../script/tests/upstream/testharness.js");
    let report = r#"<script>
        setup({output: false});
        add_completion_callback((tests, harness) => {
            document.title = JSON.stringify({
                status: harness.status, count: tests.length,
                failures: tests.filter(t => t.status !== t.PASS).map(t => [t.name, t.message])
            });
        });
    </script>"#;
    let path = std::env::temp_dir().join(format!("rust-wpt-{group}-{}.html", std::process::id()));
    let mut total = 0;
    for file in fs::read_dir(format!("script/tests/upstream/{group}")).unwrap() {
        let fixture = file.unwrap().path();
        let html = fs::read_to_string(&fixture)
            .unwrap()
            .replace(
                r#"<script src="/resources/testharness.js"></script>"#,
                &format!("<script>{harness}</script>"),
            )
            .replace(
                r#"<script src="/resources/testharnessreport.js"></script>"#,
                report,
            );
        // These CSSOM files start with synchronous tests followed by
        // promise tests that require a nested browsing context.
        let html = if group == "cssom-view" {
            let (head, tests) = html.rsplit_once("<script>").unwrap();
            let (first, _) = tests.split_once("promise_test(").unwrap();
            format!("{head}<script>{first}</script>")
                .replace(r#"<script src="resources/matchMedia.js"></script>"#, "")
        } else {
            html
        };
        fs::write(&path, html).unwrap();
        let out = Command::new(binary())
            .args([
                "--headless",
                "--virtual-time-budget=10000",
                "--width=320",
                "--height=240",
                "--file",
            ])
            .arg(&path)
            .env("PATH", "")
            .env_remove("DISPLAY")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let n = match fixture.file_name().unwrap().to_str().unwrap() {
            "no-interference-timers.html" | "matchMedia.html" => 5,
            "MediaQueryListEvent.html" => 3,
            _ => 1,
        };
        let expected = serde_json::json!({"status":0, "count":n,"failures":[]});
        let text = String::from_utf8(out.stdout).unwrap();
        let results: Option<serde_json::Value> = text
            .lines()
            .next()
            .and_then(|s| serde_json::from_str(s).ok());
        assert_eq!(
            results,
            Some(expected),
            "{fixture:?}: {text} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        total += n;
    }
    fs::remove_file(path).unwrap();
    total
}

#[test]
fn frame_boundaries_reach_the_rendered_png() {
    let path = std::env::temp_dir().join(format!("rust-frame-{}.html", std::process::id()));
    let image = path.with_extension("png");
    fs::write(
        &path,
        r#"<!doctype html><title>start</title>
        <style>body{margin:0}div{background:red;width:100px;height:100px}</style>
        <div></div><script>
        const tile = document.getElementsByTagName('DiV')[0];
        requestAnimationFrame(t => {
          document.title = "first";
          tile.style.backgroundColor = 'blue';
          requestAnimationFrame(u => {
            if (u > t && u === document.timeline.currentTime) {
              document.title = "second";
              tile.style.backgroundColor = 'lime';
            }
          });
        });
        </script>"#,
    )
    .unwrap();
    for (budget, title, rgb) in [
        (16, "start", [255, 0, 0]),
        (17, "first", [0, 0, 255]),
        (33, "first", [0, 0, 255]),
        (34, "second", [0, 255, 0]),
    ] {
        let out = Command::new(binary())
            .args([
                "--width=320",
                "--height=240",
                "--virtual-time-budget",
                &budget.to_string(),
                "--file",
            ])
            .arg(&path)
            .arg("--screenshot")
            .arg(&image)
            .env("PATH", "")
            .env_remove("DISPLAY")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            title,
            "{budget} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&image).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels[..3], rgb, "{budget}");
    }
    fs::remove_file(path).unwrap();
    fs::remove_file(image).unwrap();
}
