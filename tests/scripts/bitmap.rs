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
        assert!(!path.contains(".."));
        if path.ends_with(".png") {
            let body = fs::read(format!("{ROOT}{path}")).unwrap_or_else(|e| panic!("{path} {e}"));
            return ("200 OK".into(), "image/png".into(), body);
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
fn generated(folder: &str, prefix: &str, count: usize) {
    let dir = format!("/html/canvas/element/{folder}");
    let mut files = fs::read_dir(format!("{ROOT}{dir}"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(prefix) && name.ends_with(".html"))
        .collect::<Vec<_>>();
    files.sort();
    assert_eq!(files.len(), count);
    for file in files {
        let tests = match file.as_str() {
            "2d.state.saverestore.fillStyle.html"
            | "2d.state.saverestore.globalAlpha.html"
            | "2d.state.saverestore.globalCompositeOperation.html" => 4,
            _ => 1,
        };
        upstream(&format!("{dir}/{file}"), tests);
    }
}
#[test]
fn image_data() {
    generated("pixel-manipulation", "2d.imageData.", 27);
}
#[test]
fn draw_image() {
    generated("drawing-images-to-the-canvas", "2d.drawImage.", 26);
}
#[test]
fn transformations() {
    generated("transformations", "2d.transformation.", 22);
}
#[test]
fn composite() {
    generated("compositing", "2d.composite.", 74);
}
#[test]
fn canvas_state() {
    generated("the-canvas-state", "2d.state.", 7);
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

#[test]
fn transformed_canvas_pixels() {
    let result=run(vec![r#"
    function surface(w,h){
        const c=document.createElement('canvas');
        c.width=w;c.height=h;return c.getContext("2d");
    }
    function pixel(ctx,x,y){return ctx.getImageData(x,y,1,1).data;}
    const red=[255,0,0,255], blue=[0,0,255,255], empty=[0,0,0,0];
    test(()=>{
        const src=surface(2,1), dst=surface(6,1);
        src.fillStyle='red';src.fillRect(0,0,1,1);
        src.fillStyle='blue';src.fillRect(1,0,1,1);
        dst.imageSmoothingEnabled=false;
        dst.drawImage(src.canvas,-1,0,3,1,0,0,6,1);
        assert_array_equals(pixel(dst,1,0),empty);
        assert_array_equals(pixel(dst,2,0),red);
        assert_array_equals(pixel(dst,4,0),blue);
        dst.save();dst.translate(6,0);dst.scale(-1,1);
        dst.drawImage(dst.canvas,0,0,6,1);dst.restore();
        assert_array_equals(pixel(dst,0,0),blue);
        assert_array_equals(pixel(dst,3,0),red);
        dst.drawImage(src.canvas,0,0,1e30,1);
        assert_array_equals(pixel(dst,5,0),red);
    }, "Clipped, reflected self-copy and large destination");
    test(()=>{
        const s=surface(2,1), d=surface(4,1);
        s.putImageData(new ImageData(new Uint8ClampedArray([...red,0,0,255,0]),2),0,0);
        d.drawImage(s.canvas,0,0,4,1);
        assert_array_equals(pixel(d,1,0),[255,0,0,191]);
        assert_array_equals(pixel(d,2,0),[255,0,0,64]);
        assert_array_equals(pixel(d,3,0),empty);
        d.save();d.imageSmoothingEnabled=false;d.restore();
        assert_true(d.imageSmoothingEnabled);
    }, "Premultiplied sampling and state");
    test(()=>{
        const c=surface(8,8);
        c.fillStyle="red";c.rect(0,0,8,8);c.rect(2,2,4,4);
        c.save();c.clip("evenodd");c.fillRect(0,0,8,8);
        assert_array_equals(pixel(c,1,1),red);
        assert_array_equals(pixel(c,2,2),empty);
        c.beginPath();c.rect(0,0,4,8);c.clip();
        c.clearRect(0,0,8,8);
        assert_array_equals(pixel(c,1,1),empty);
        assert_array_equals(pixel(c,7,7),red);
        c.restore();c.fillStyle="blue";c.fill();
        assert_array_equals(pixel(c,3,3),blue);
        c.save();c.strokeStyle="red";c.lineWidth=2;c.strokeRect(2,2,4,4);
        assert_array_equals(pixel(c,1,3),red);
        c.canvas.width=8;c.restore();
        assert_equals(c.lineWidth,1);c.fill();assert_array_equals(pixel(c,1,1),empty);
    }, "Intersected clips, path persistence and resize");
    promise_test(async t=>{
        const s=surface(1,1),d=surface(2,2);
        const n={valueOf(){s.fillStyle="red";s.fillRect(0,0,1,1);return 0;}};
        d.drawImage(s.canvas,n,0,1,1);
        assert_array_equals(pixel(d,0,0),red);
        const b=await createImageBitmap(s.canvas);
        for(const count of [1,2,4,6,7,8]){
            assert_throws_js(TypeError,()=>d.drawImage(b,...Array(count-1).fill(1)));
        }
        assert_throws_dom('InvalidStateError',()=>d.drawImage(b,0,{valueOf(){b.close();return 1;}}));
    }, "Convert coordinates before snapshot and validate overloads");
    "#.into()]);
    assert_eq!(result, json!({"status":0,"count":4,"failures":[]}));
}

#[test]
fn atlas_zoom_crops_the_source() {
    let html = include_str!("../../examples/atlas.html").replace(
        "</html>",
        r#"<script>
        function sample(ctx,x,y) {return ctx.getImageData(x,y,1,1).data.join(',')}
        const original=sample(view,335,185);
        el('peak').click();
        const peak=sample(view,335,185);
        const expectedPeak=sample(g,580,185);
        el('car').click();
        const car=sample(view,335,185);
        const expectedCar=sample(g,1200,240);
        if (peak===expectedPeak && car===expectedCar && car!==peak && car!==original)
            document.title='atlas-crops-ok';
        </script></html>"#,
    );
    let text = super::parser::run("atlas-zoom", &html);
    assert!(
        text.contains("atlas-crops-ok") && text.contains("숲 위의 빨간 케이블카"),
        "{text}"
    );
}
