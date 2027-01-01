// Chromium's Window WPTs. Keep the real HTML, harness and canvas helper,
// including asynchronous load callbacks and the JSON base64 fixture.
use super::{
    events::{HARNESS, REPORT},
    file_api::run,
    modules::serve_raw,
};
use serde_json::{Value, json};
use std::fs;

const ROOT: &str = "script/tests/upstream";
fn upstream(path: &str, count: usize) {
    const BASE64_HTML: &str = concat!(
        "<!doctype html><title>base64</title>",
        r#"<script src="/resources/testharness.js"></script>"#,
        r#"<script src="/resources/testharnessreport.js"></script>"#,
        r#"<script src="base64.any.js"></script>"#
    );
    let (title, requests) = serve_raw(path, |path, _, _, _| {
        // The pinned CSS references a missing checkerboard background.
        if path.ends_with("/images/background.png") {
            return ("404 Not Found".into(), "text/plain".into(), vec![]);
        }
        let (mime, body) = match path {
            "/resources/testharness.js" => ("text/javascript", HARNESS.to_owned()),
            "/resources/testharnessreport.js" => ("text/javascript", REPORT.to_owned()),
            "/html/canvas/resources/canvas-tests.css" => (
                "text/css",
                include_str!("../../script/tests/upstream/html/canvas/resources/canvas-tests.css")
                    .to_owned(),
            ),
            "/html/webappapis/atob/base64.any.html" => ("text/html", BASE64_HTML.to_owned()),
            _ => {
                assert!(!path.contains(".."));
                let mime = if path.ends_with(".html") {
                    "text/html"
                } else if path.ends_with(".json") {
                    "application/json"
                } else {
                    "text/javascript"
                };
                (
                    mime,
                    fs::read_to_string(format!("{ROOT}{path}"))
                        .unwrap_or_else(|e| panic!("{path} {e}")),
                )
            }
        };
        ("200 OK".into(), mime.into(), body.into_bytes())
    });
    let result = serde_json::from_str::<Value>(&title)
        .unwrap_or_else(|_| panic!("{path} {title} {requests:?}"));
    assert_eq!(
        result,
        json!({"status":0,"count":count,"failures":[]}),
        "{path} {requests:?}"
    );
}

#[test]
fn base64() {
    upstream("/html/webappapis/atob/base64.any.html", 380);
}
#[test]
fn bitmap_sources() {
    for (name, count) in [("blob-invalidtype", 1), ("sizeOverflow", 7)] {
        upstream(
            &format!("/html/canvas/element/manual/imagebitmap/createImageBitmap-{name}.html"),
            count,
        );
    }
}
#[test]
fn image_data() {
    let mut files = fs::read_dir(format!("{ROOT}/html/canvas/element/pixel-manipulation"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("2d.imageData.") && name.ends_with(".html"))
        .collect::<Vec<_>>();
    files.sort();
    assert_eq!(files.len(), 27);
    for file in files {
        upstream(
            &format!("/html/canvas/element/pixel-manipulation/{file}"),
            1,
        );
    }
}

#[test]
fn pixels_and_transfer() {
    let result=run(vec![r#"
    promise_test(async t=>{
        const c=document.createElement('canvas');
        c.width=2;c.height=2;
        const ctx=c.getContext('2d');
        assert_equals(ctx.canvas,c);
        assert_equals(ctx,c.getContext('2d'));
        const src=new ImageData(new Uint8ClampedArray([
            255,0,0,255, 0,255,0,255,
            0,0,255,255, 255,255,255,255]),2);
        ctx.putImageData(src,0,0);
        const request=createImageBitmap(c,2,2,-2,-2,{imageOrientation:'flipY'});
        c.width=2;
        const bitmap=await request;
        assert_array_equals(ctx.getImageData(0,0,1,1).data,[0,0,0,0]);
        const copy=structuredClone([bitmap,bitmap],{transfer:[bitmap]});
        assert_equals(copy[0],copy[1]);
        assert_equals(bitmap.width,0);
        ctx.drawImage(copy[0],0,0);
        assert_array_equals(ctx.getImageData(0,0,2,2).data,[0,0,255,255,255,255,255,255,255,0,0,255,0,255,0,255]);
        copy[0].close();copy[0].close();
        await promise_rejects_dom(t,"InvalidStateError",createImageBitmap(copy[0]));
        assert_throws_dom("DataCloneError",()=>structuredClone(copy[0]));
    },'Canvas snapshot, negative crop, flip and transfer');
    promise_test(async t=>{
        const raw=new Uint8ClampedArray(24);
        const data=new ImageData(raw.subarray(4,20),2);
        data.data.set([1,2,3,255]);
        const b=await createImageBitmap(data,-1,0,3,2,{resizeHeight:4,resizeQuality:"pixelated"});
        assert_equals(b.width,6);
        assert_equals(b.height,4);
        const c=document.createElement("canvas").getContext('2d');
        c.drawImage(b,0,0);
        assert_array_equals(c.getImageData(0,0,3,1).data,[0,0,0,0,0,0,0,0,1,2,3,255]);
        const other=structuredClone(data);
        raw.fill(0);
        assert_equals(other.data[0],1);
        structuredClone(raw,{transfer:[raw.buffer]});
        await promise_rejects_dom(t,'InvalidStateError',createImageBitmap(data));
        assert_throws_dom('DataCloneError',()=>structuredClone(data));
    },'Offset views, padding, resize and detached ImageData');
    promise_test(async t=>{
        const image=await createImageBitmap(new ImageData(2,1));
        const buffer=new ArrayBuffer(8);
        assert_throws_dom('DataCloneError',()=>structuredClone(image,{transfer:[image,image]}));
        assert_equals(image.width,2);
        assert_throws_dom('DataCloneError',()=>structuredClone({image,get last(){image.close();return 1;}},{transfer:[image,buffer]}));
        assert_equals(buffer.byteLength,8);
    },'Validate the entire transfer list again after getters');
    promise_test(async t=>{
        let step=0;
        const p=createImageBitmap(new Blob()).catch(e=>{assert_equals(step,1);assert_equals(e.name,'InvalidStateError')});
        await Promise.resolve();step++;
        await p;
        await promise_rejects_js(t,RangeError,createImageBitmap(new Blob(),0,0,0,1));
        await promise_rejects_js(t,TypeError,createImageBitmap(new Blob(),{resizeWidth:Infinity}));
        await promise_rejects_dom(t,"InvalidStateError",createImageBitmap(new ImageData(1,1),{resizeWidth:0}));
    },'Decode failure and invalid argument timing');
    "#.into()]);
    assert_eq!(result, json!({"status":0,"count":4,"failures":[]}));
}

#[test]
fn bitmap_reaches_renderer() {
    use std::{io::BufReader, process::Command};
    let file = std::env::temp_dir().join(format!("canvas-{}.html", std::process::id()));
    let image = file.with_extension("png");
    fs::write(
        &file,
        r#"<!doctype html><title>waiting</title>
    <style>body{margin:0}canvas{display:block}</style>
    <canvas id="out" width="100" height="70"></canvas>
    <script>
    const canvas=document.getElementById('out');
    const ctx=canvas.getContext('2d');
    ctx.fillStyle='rgb(6, 80, 200)';
    ctx.fillRect(0,0,100,70);
    ctx.fillStyle='#0f0';
    ctx.fillRect(0,0,100,35);
    createImageBitmap(canvas,{imageOrientation:'flipY'}).then(b=>{
        ctx.drawImage(b,0,0);
        ctx.clearRect(0,0,20,20);
        document.title="painted";
    });
    </script>"#,
    )
    .unwrap();
    let output = Command::new(super::binary())
        .args([
            "--width=320",
            "--height=240",
            "--virtual-time-budget=10",
            "--file",
        ])
        .arg(&file)
        .arg("--screenshot")
        .arg(&image)
        .env("PATH", "")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "painted");
    let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&image).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    for (x, y, expected) in [
        (5, 5, [255, 255, 255]),
        (40, 10, [6, 80, 200]),
        (40, 50, [0, 255, 0]),
    ] {
        let i = info.line_size * y + x * info.color_type.samples();
        assert_eq!(&pixels[i..i + 3], &expected, "({x},{y})");
    }
    fs::remove_file(file).unwrap();
    fs::remove_file(image).unwrap();
}

#[test]
fn demo_uses_latest_selection() {
    let html = include_str!("../../examples/bitmap.html").replace(
        "</html>",
        r#"<script>
    document.getElementById('day').click();
    document.getElementById('night').click();
    </script></html>"#,
    );
    let text = super::parser::run("bitmap-demo", &html);
    assert!(text.contains("밤 · 수면에 비친 풍경"), "{text}");
}
