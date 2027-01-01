use super::binary;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
const HTML: &str = r#"<!doctype html>
<base href="/art/"><style>body{margin:0}img{display:block}
img[src="fallback.png"]{margin-left:10px}</style>
<picture>
<source media="(max-width: 600px)" type="image/unsupported" srcset="unsupported.png">
<source media="screen and (max-width: 600px)" type="image/png" srcset="small.png 1x, sharp.png 2x">
<img id="test" src="fallback.png" sizes="(min-width: 800px) calc(50vw - 30px), 300px" srcset="medium.png 320w, large.png 600w">
<source srcset="too-late.png">
</picture>
<script>
const el=document.querySelector('#test');
window.onload=()=>{document.title=[el.currentSrc,el.src,window.innerWidth,window.devicePixelRatio,el.naturalWidth,el.naturalHeight].join(' ')};
</script>"#;

fn png(color: [u8; 3]) -> Vec<u8> {
    let mut data = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut data, 64, 64);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&color.repeat(4096))
            .unwrap();
    }
    data
}

#[test]
fn one_selected_image_is_requested_and_painted() {
    let exe = binary();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let server = thread::spawn(move || {
        let mut paths = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            let Ok((mut conn, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut headers = BufReader::new(&conn).lines();
            let first = headers.next().unwrap().unwrap();
            let path = first.split_whitespace().nth(1).unwrap();
            for line in headers {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let (mime, bytes) = match path {
                "/" => ("text/html", HTML.as_bytes().to_vec()),
                "/art/small.png" => ("image/png", png([255, 0, 0])),
                "/art/sharp.png" => ("image/png", png([0, 255, 0])),
                "/art/medium.png" => ("image/png", png([0, 0, 255])),
                "/art/large.png" => ("image/png", png([255, 0, 255])),
                _ => ("image/png", png([0; 3])),
            };
            paths.push(path.to_owned());
            write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",bytes.len()).unwrap();
            conn.write_all(&bytes).unwrap();
        }
        paths
    });
    let mut requests = Vec::new();
    let output = std::env::temp_dir().join(format!("rust-srcset-{}.png", std::process::id()));
    for (width, dpr, name, natural, color) in [
        (480, 1, "small", 64, [255, 0, 0]),
        (960, 2, "sharp", 32, [0, 255, 0]),
        // Blink truncates 64 * (1 / (320 / 300)) after f32 rounding.
        (720, 1, "medium", 59, [0, 0, 255]),
        (960, 1, "large", 48, [255, 0, 255]),
    ] {
        let path = format!("/art/{name}.png");
        requests.extend(["/".to_owned(), path.clone()]);
        let result = Command::new(exe)
            .args([
                "--width",
                &width.to_string(),
                "--height",
                "320",
                "--device-scale-factor",
                &dpr.to_string(),
                "--screenshot",
            ])
            .arg(&output)
            .arg(&origin)
            .env("PATH", "")
            .env_remove("DISPLAY")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let title = String::from_utf8(result.stdout).unwrap();
        assert_eq!(
            title.trim(),
            format!(
                "{origin}{path} {origin}/art/fallback.png {} {dpr} {natural} {natural}",
                width / dpr
            ),
            "{:?}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut decoder = png::Decoder::new(BufReader::new(std::fs::File::open(&output).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.next_frame(&mut pixels).unwrap();
        let sample = |x: usize| {
            let pos = 4 * (width as usize * 30 + x);
            &pixels[pos..pos + 3]
        };
        assert_eq!(sample(3), [255; 3], "authored src should match CSS");
        assert_eq!(sample(30), color, "{name}");
        let edge = ((10 + natural) * dpr) as usize;
        assert_eq!(sample(edge - 2), color, "intrinsic image width for {name}");
        assert_eq!(
            sample(edge + 2),
            [255; 3],
            "intrinsic image width for {name}"
        );
    }
    done.store(true, Ordering::SeqCst);
    assert_eq!(server.join().unwrap(), requests);
    std::fs::remove_file(output).unwrap();
}
