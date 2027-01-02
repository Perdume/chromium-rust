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
const UNUSED_FACE: &str = "/html/canvas/element/text/2d.text.draw.fontface.notinpage.html";

fn upstream(path: &str, count: usize) {
    canvas_document(path, count, false);
}

fn canvas_document(path: &str, count: usize, load_before_drawing: bool) {
    const BASE64_HTML: &str = concat!(
        "<!doctype html><title>base64</title>",
        r#"<script src="/resources/testharness.js"></script>"#,
        r#"<script src="/resources/testharnessreport.js"></script>"#,
        r#"<script src="base64.any.js"></script>"#
    );
    let (title, requests) = serve_raw(path, move |path, _, _, _| {
        // The pinned CSS references a missing checkerboard background.
        if path.ends_with("/images/background.png")
            || matches!(
                path,
                "/images/no-such-image-really.png"
                    | "/images/not-found-at-all.png"
                    | "/html/canvas/element/images/red.png"
            )
        {
            return ("404 Not Found".into(), "text/plain".into(), vec![]);
        }
        assert!(!path.contains(".."));
        if path.ends_with(".otf") {
            return (
                "200 OK".into(),
                "font/otf".into(),
                fs::read(format!("{ROOT}{path}")).unwrap(),
            );
        }
        if path.ends_with(".ttf") {
            return (
                "200 OK".into(),
                "font/ttf".into(),
                fs::read(format!("{ROOT}{path}")).unwrap_or_else(|e| panic!("{path} {e}")),
            );
        }
        if path.ends_with(".gif") {
            return (
                "200 OK".into(),
                "image/gif".into(),
                fs::read(format!("{ROOT}{path}")).unwrap(),
            );
        }
        if path.ends_with(".png") {
            let body = fs::read(format!("{ROOT}{path}")).unwrap_or_else(|e| panic!("{path} {e}"));
            return ("200 OK".into(), "image/png".into(), body);
        }
        let (mime, body) = match path {
            UNUSED_FACE if load_before_drawing => (
                "text/html",
                fs::read_to_string(format!("{ROOT}{path}"))
                    .unwrap()
                    .replace(
                        "await document.fonts.ready;",
                        "await document.fonts.load('67px CanvasTest', 'AA');",
                    ),
            ),
            "/resources/testharness.js" => ("text/javascript", HARNESS.to_owned()),
            "/resources/testharnessreport.js" => ("text/javascript", REPORT.to_owned()),
            "/html/canvas/resources/canvas-tests.css" => (
                "text/css",
                include_str!("../../script/tests/upstream/html/canvas/resources/canvas-tests.css")
                    .to_owned(),
            ),
            "/html/webappapis/atob/base64.any.html" => ("text/html", BASE64_HTML.to_owned()),
            "/css/css-font-loading/fontface-override-descriptor-getter-setter.sub.html" => (
                "text/html",
                fs::read_to_string(format!("{ROOT}{path}"))
                    .unwrap()
                    .replace("{{host}}", "127.0.0.1"),
            ),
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
    if path == UNUSED_FACE {
        assert_eq!(
            requests
                .iter()
                .filter(|url| *url == "/fonts/CanvasTest.ttf")
                .count(),
            1
        );
        if !load_before_drawing {
            // The original WPT draws before the previously unused face arrives.
            // Require the pinned Chromium failure, including the exact pixel.
            super::events::check_result_baseline(
                &result,
                count,
                include_str!(
                    "../../script/tests/upstream/html/canvas/element/text/2d.text.draw.fontface.notinpage-expected.txt"
                ),
            );
            return;
        }
    }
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
    for (name, count) in [
        ("blob-invalidtype", 1),
        ("sizeOverflow", 7),
        ("drawImage-closed", 1),
    ] {
        upstream(
            &format!("/html/canvas/element/manual/imagebitmap/createImageBitmap-{name}.html"),
            count,
        );
    }
}
fn generated(folder: &str, prefix: &str, count: usize) {
    group(&format!("/html/canvas/element/{folder}"), prefix, count);
}
fn group(dir: &str, prefix: &str, count: usize) {
    let mut files = fs::read_dir(format!("{ROOT}{dir}"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(prefix) && name.ends_with(".html"))
        // These two documents form a visual reftest in path_clip_scale.
        .filter(|name| {
            !matches!(
                name.as_str(),
                "2d.path.clip.scale.html" | "2d.path.clip.scale-expected.html"
            )
        })
        .collect::<Vec<_>>();
    files.sort();
    assert_eq!(files.len(), count);
    for file in files {
        let tests = match file.as_str() {
            "fontface-override-descriptor-getter-setter.sub.html" => 24,
            "fontfacesetloadevent-constructor.html" => 2,
            "fontface-css-connected-descriptors.html" => 12,
            "fontface-invalid-family.tentative.html" => 9,
            "fontface-width.html" => 5,
            "offscreencanvas.constructor.html"
            | "offscreencanvas.transfercontrol.to.offscreen.html" => 3,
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
    generated("drawing-images-to-the-canvas", "2d.drawImage.", 35);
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

#[test]
fn export_formats() {
    group(
        "/html/semantics/embedded-content/the-canvas-element",
        "to",
        24,
    );
}
#[test]
fn offscreen_constructor() {
    group(
        "/html/canvas/offscreen/manual/the-offscreen-canvas",
        "offscreencanvas.",
        2,
    );
}
#[test]
fn offscreen_host() {
    group("/html/canvas/offscreen/canvas-host", "2d.", 32);
}
#[test]
fn offscreen_pixels() {
    group("/html/canvas/offscreen/pixel-manipulation", "2d.", 17);
}
#[test]
fn offscreen_state() {
    group("/html/canvas/offscreen/the-canvas-state", "2d.", 7);
}
#[test]
fn offscreen_transform() {
    group("/html/canvas/offscreen/transformations", "2d.", 22);
}
#[test]
fn offscreen_composite() {
    group("/html/canvas/offscreen/compositing", "2d.", 74);
}
#[test]
fn offscreen_draw() {
    group(
        "/html/canvas/offscreen/drawing-images-to-the-canvas",
        "2d.",
        25,
    );
}

#[test]
fn canvas_roundtrips() {
    let result=run(vec![r##"
    function pixels(source,w=2,h=1){
        const g=new OffscreenCanvas(w,h).getContext("2d");
        g.drawImage(source,0,0);
        return g.getImageData(0,0,w,h).data;
    }
    promise_test(async t=>{
        const canvas=document.createElement("canvas");
        canvas.width=2;canvas.height=1;
        const ctx=canvas.getContext("2d");
        ctx.fillStyle="#f00";ctx.fillRect(0,0,1,1);
        const data=canvas.toDataURL();
        let step=0;
        const pending=new Promise(resolve=>{
            canvas.toBlob(t.step_func(b=>{assert_equals(step,1);resolve(b)}),"image/png");
        });
        ctx.fillStyle="blue";ctx.fillRect(0,0,2,1);
        await Promise.resolve();step=1;
        const blob=await pending;
        assert_true(blob instanceof Blob);
        assert_equals(data,"data:image/png;base64,"+btoa(String.fromCharCode(...await blob.bytes())));
        assert_array_equals(pixels(await createImageBitmap(blob)),[255,0,0,255,0,0,0,0]);
        assert_throws_js(TypeError,()=>canvas.toBlob(null));
    },"toBlob takes a snapshot before the callback and preserves PNG pixels");
    promise_test(async t=>{
        const canvas=new OffscreenCanvas(2,1);
        await promise_rejects_dom(t,'InvalidStateError',canvas.convertToBlob());
        assert_throws_dom('InvalidStateError',()=>canvas.transferToImageBitmap());
        const ctx=canvas.getContext("2d");
        assert_true(canvas instanceof EventTarget);
        assert_true(ctx instanceof OffscreenCanvasRenderingContext2D);
        assert_false(ctx instanceof CanvasRenderingContext2D);
        assert_equals(ctx.canvas,canvas);
        ctx.fillStyle="#00ff00";ctx.fillRect(0,0,1,1);
        const log=[];
        const p=canvas.convertToBlob({get type(){log.push("type");return "image/weBP"},
           get quality(){log.push("quality");return 1}});
        assert_array_equals(log,["quality","type"]);
        const first=canvas.transferToImageBitmap();
        assert_equals(ctx.fillStyle,"#00ff00");
        const next=canvas.transferToImageBitmap();
        assert_array_equals(pixels(first),[0,255,0,255,0,0,0,0]);
        assert_array_equals(pixels(next),[0,0,0,0,0,0,0,0]);
        const b=await p;
        assert_equals(b.type,"image/webp");
        assert_array_equals(pixels(await createImageBitmap(b)),pixels(first));
        canvas.width=0;
        await promise_rejects_dom(t,"IndexSizeError",canvas.convertToBlob());
    },"WebP snapshot, bitmap move, state and size errors");
    promise_test(async t=>{
        const s=new OffscreenCanvas(16,16);
        const g=s.getContext("2d");
        g.fillStyle="rgba(255,0,0,0.5)";g.fillRect(0,0,16,16);
        const b=await s.convertToBlob({type:"image/jpeg",quality:0.95});
        assert_equals(b.type,"image/jpeg");
        const rgb=pixels(await createImageBitmap(b));
        assert_approx_equals(rgb[0],128,3);
        assert_approx_equals(rgb[1],0,3);
        assert_equals(rgb[3],255);
        assert_equals((await s.convertToBlob({type:"image/jpeg;quality=1"})).type,"image/png");
        await promise_rejects_js(t,TypeError,s.convertToBlob({quality:Symbol()}));
    },"JPEG composites on black and unknown types fall back to PNG");
    test(()=>{
        const canvas=new OffscreenCanvas(1,1),ctx=canvas.getContext("2d",{alpha:false});
        assert_array_equals(ctx.getImageData(0,0,1,1).data,[0,0,0,255]);
        ctx.fillStyle="rgba(0,255,0,0.5)";ctx.fillRect(0,0,1,1);
        assert_array_equals(ctx.getImageData(0,0,1,1).data,[0,128,0,255]);
        ctx.clearRect(0,0,1,1);
        assert_array_equals(ctx.getImageData(0,0,1,1).data,[0,0,0,255]);
        canvas.width=1;
        assert_array_equals(pixels(canvas.transferToImageBitmap(),1,1),[0,0,0,255]);
    },"Opaque contexts stay opaque across reset and bitmap transfer");
    "##.into()]);
    assert_eq!(result, json!({"status":0,"count":4,"failures":[]}));
}
#[test]
fn offscreen_transfer() {
    let result=run(vec![r#"
    test(()=>{
        const a=new OffscreenCanvas(4,3);
        assert_throws_dom('DataCloneError',()=>structuredClone(a));
        assert_throws_dom('DataCloneError',()=>structuredClone(a,{transfer:[a,a]}));
        const [b,c]=structuredClone([a,a],{transfer:[a]});
        assert_equals(b,c);
        assert_equals(a.width,0);assert_equals(a.height,0);
        assert_equals(b.width,4);assert_equals(b.height,3);
        assert_throws_dom('DataCloneError',()=>structuredClone(a,{transfer:[a]}));
        assert_throws_dom('InvalidStateError',()=>a.getContext('2d'));
        assert_throws_dom('InvalidStateError',()=>a.transferToImageBitmap());
        b.getContext("2d");
        assert_throws_dom('InvalidStateError',()=>structuredClone(b,{transfer:[b]}));
    },"Transfer-only canvases preserve aliases and reject invalid states");
    test(()=>{
        const a=new OffscreenCanvas(2,2), b=new ArrayBuffer(8);
        assert_throws_dom("InvalidStateError",()=>structuredClone({a,b,get last(){a.getContext("2d");return true}},{transfer:[b,a]}));
        assert_equals(b.byteLength,8);
        assert_equals(a.width,2);
    },"Recheck context creation before committing transferables");
    promise_test(async t=>{
        const el=document.createElement("canvas");
        el.width=1;el.height=1;
        const off=el.transferControlToOffscreen();
        const target=structuredClone(off,{transfer:[off]});
        await promise_rejects_dom(t,'InvalidStateError',off.convertToBlob());
        assert_throws_dom("InvalidStateError",()=>{el.width=1});
        const ctx=target.getContext("2d");
        target.width=3;ctx.fillStyle="red";ctx.fillRect(0,0,3,1);
        assert_equals(el.width,1);
        const before=await createImageBitmap(el);
        assert_equals(before.width,1);
        const after=await createImageBitmap(el);
        assert_equals(after.width,3);
        const copy=new OffscreenCanvas(3,1).getContext("2d");
        copy.drawImage(after,0,0);
        assert_array_equals(copy.getImageData(2,0,1,1).data,[255,0,0,255]);
    },"A transferred canvas presents asynchronously to the same placeholder");
    "#.into()]);
    assert_eq!(result, json!({"status":0,"count":3,"failures":[]}));
}

#[test]
fn window_names() {
    let result = run(vec![
        r#"
    test(()=>{
        const c=document.createElement('canvas');
        c.id='paintSurface';document.body.appendChild(c);
        assert_equals(paintSurface,c);
        assert_true('paintSurface' in window);
        assert_equals(c.paintSurface,undefined);
        const f=document.createElement('form');
        f.setAttribute("name","paintSurface");document.body.appendChild(f);
        const items=window.paintSurface;
        assert_true(items instanceof HTMLCollection);
        assert_equals(items.length,2);
        assert_equals(items[0],c);assert_equals(items[1],f);
        f.remove();assert_equals(items.length,1);
        window.paintSurface=42;assert_equals(paintSurface,42);
        delete window.paintSurface;assert_equals(paintSurface,c);
        c.id="document";
        assert_false('paintSurface' in window);
        assert_equals(window.document.body.parentElement.tagName,"HTML");
        c.remove();
    },"Named elements are live, window-only, and shadowed by own properties");
    "#
        .into(),
    ]);
    assert_eq!(result, json!({"status":0,"count":1,"failures":[]}));
}

#[test]
fn pond_format_selection() {
    let html = include_str!("../../examples/pond.html").replace(
        "</html>",
        r#"<script>
        document.getElementById("jpeg").click();
        document.getElementById("webp").click();
        </script></html>"#,
    );
    let text = super::parser::run("pond", &html);
    assert!(
        text.contains("WebP로 저장한 그림") && text.contains("KiB"),
        "{text}"
    );
}

#[test]
fn offscreen_message_port() {
    let result = run(vec![
        r#"
    promise_test(async t=>{
        const {port1,port2}=new MessageChannel();
        const canvas=new OffscreenCanvas(5,3);
        const received=new Promise(r=>port2.onmessage=r);
        port1.postMessage([canvas,canvas],[canvas]);
        assert_equals(canvas.width,0);
        const {data,ports}=await received;
        assert_equals(ports.length,0);
        assert_equals(data[0],data[1]);
        assert_true(data[0] instanceof OffscreenCanvas);
        assert_equals(data[0].height,3);
        const ctx=data[0].getContext("2d");
        ctx.fillStyle="red";ctx.fillRect(0,0,5,3);
        assert_array_equals(ctx.getImageData(4,2,1,1).data,[255,0,0,255]);
        port1.close();port2.close();
    },"OffscreenCanvas transfer over MessagePort");
    "#
        .into(),
    ]);
    assert_eq!(result, json!({"status":0,"count":1,"failures":[]}));
}

#[test]
fn renderer_ownership_and_readback() {
    let result = run(vec![
        r#"
    function pixel(source){
        const d=new OffscreenCanvas(1,1).getContext("2d");
        d.drawImage(source,0,0);
        return d.getImageData(0,0,1,1).data;
    }
    test(()=>{
        assert_throws_js(TypeError,()=>new ImageBitmapRenderingContext());
        const a=document.createElement("canvas");
        const ctx=a.getContext("bitmaprenderer");
        assert_true(ctx instanceof ImageBitmapRenderingContext);
        assert_equals(ctx.canvas,a);
        assert_equals(ctx,a.getContext("bitmaprenderer"));
        assert_equals(a.getContext("2d"),null);
        assert_throws_dom("InvalidStateError",()=>a.transferControlToOffscreen());
        assert_throws_js(TypeError,()=>ctx.transferFromImageBitmap());
        assert_throws_js(TypeError,()=>ctx.transferFromImageBitmap(a));
        const b=new OffscreenCanvas(2,2);
        b.getContext('2d');
        assert_equals(b.getContext('bitmaprenderer'),null);
    },'Context identity, ownership and Web IDL');
    promise_test(async t=>{
        const a=new OffscreenCanvas(5,3),dest=a.getContext("bitmaprenderer");
        assert_throws_dom("UnknownError",()=>a.transferToImageBitmap());
        const src=new OffscreenCanvas(2,1),ctx=src.getContext("2d");
        ctx.fillStyle="red";ctx.fillRect(0,0,2,1);
        const b=src.transferToImageBitmap(),copy=structuredClone(b);
        dest.transferFromImageBitmap(b);
        assert_equals(b.width,0);assert_equals(b.height,0);
        assert_equals(a.width,5);assert_equals(a.height,3);
        assert_array_equals(pixel(copy),[255,0,0,255]);
        assert_throws_dom("InvalidStateError",()=>dest.transferFromImageBitmap(b));
        assert_array_equals(pixel(a),[255,0,0,255]);
        const exported=await createImageBitmap(await a.convertToBlob());
        assert_equals(exported.width,2);
        const result=a.transferToImageBitmap();
        assert_equals(result.width,2);assert_equals(result.height,1);
        assert_array_equals(pixel(result),[255,0,0,255]);
        const next=a.transferToImageBitmap();
        assert_equals(next.width,2);assert_array_equals(pixel(next),[0,0,0,0]);
        dest.transferFromImageBitmap(null);
        const blank=a.transferToImageBitmap();
        assert_equals(blank.width,5);assert_equals(blank.height,3);
        assert_array_equals(pixel(blank),[0,0,0,0]);
    },'Bitmap size, move, detached input and reset to transparent black');
    promise_test(async t=>{
        const c=document.createElement("canvas");
        c.width=1;c.height=1;
        const off=c.transferControlToOffscreen();
        const ctx=off.getContext("bitmaprenderer");
        const src=new ImageData(new Uint8ClampedArray([32,60,80,255]),1);
        ctx.transferFromImageBitmap(await createImageBitmap(src));
        assert_array_equals(pixel(c),[0,0,0,0]);
        await createImageBitmap(src);
        assert_array_equals(pixel(c),[32,60,80,255]);
    },"Bitmap renderer presents to placeholder in a later task");
    "#
        .into(),
    ]);
    assert_eq!(result, json!({"status":0,"count":3,"failures":[]}));
}

#[test]
fn image_lifecycle() {
    let result = run(vec![
        r#"
    function sample(){
        const c=document.createElement('canvas');c.width=2;c.height=1;
        const ctx=c.getContext("2d");ctx.fillStyle="red";ctx.fillRect(0,0,1,1);
        return c.toDataURL();
    }
    promise_test(async t=>{
        const img=new Image(20,10);
        assert_true(img instanceof HTMLImageElement);
        assert_equals(img.ownerDocument,document);
        assert_equals(Image.prototype,HTMLImageElement.prototype);
        assert_equals(img.getAttribute("width"),"20");
        assert_true(img.complete);
        assert_equals(img.naturalWidth,0);
        const src=sample();
        img.src=src;
        assert_false(img.complete);
        const events=[];
        img.onload=e=>events.push([e.type,e.isTrusted,e.target===img].join(','));
        await Promise.all([img.decode(),img.decode()]);
        assert_array_equals(events,["load,true,true"]);
        assert_true(img.complete);
        assert_equals(img.currentSrc,src);
        assert_equals(img.width,20);
        assert_equals(img.naturalWidth,2);
        img.removeAttribute("width");
        assert_equals(img.width,2);
        const b=await createImageBitmap(img);
        img.removeAttribute("src");
        assert_equals(b.width,2);
        assert_equals(img.naturalWidth,0);
        const g=new OffscreenCanvas(1,1).getContext("2d");
        g.drawImage(b,0,0);
        assert_array_equals(g.getImageData(0,0,1,1).data,[255,0,0,255]);
    },"Image, reflected dimensions, asynchronous decode and immutable bitmap");
    promise_test(async t=>{
        const img=document.createElement("img");
        const log=[];
        img.onerror=()=>log.push("error");img.onload=()=>log.push("load");
        const g=new OffscreenCanvas(1,1).getContext("2d");
        await promise_rejects_dom(t,"EncodingError",img.decode());
        img.src="data:image/png,invalid";
        const previous=img.decode();
        img.setAttribute("src",sample());
        g.drawImage(img,0,0);
        await promise_rejects_dom(t,"EncodingError",previous);
        await img.decode();
        assert_array_equals(log,["load"]);
        img.src="data:image/png,invalid";
        await promise_rejects_dom(t,"EncodingError",img.decode());
        assert_true(img.complete);
        assert_array_equals(log,["load","error"]);
        assert_throws_dom("InvalidStateError",()=>g.drawImage(img,0,0));
        await promise_rejects_dom(t,"InvalidStateError",createImageBitmap(img));
    },"Replacement suppresses stale events and broken images reject decoding");
    "#
        .into(),
    ]);
    assert_eq!(result, json!({"status":0,"count":2,"failures":[]}));
}

#[test]
fn image_redirect_cannot_expose_pixels() {
    use std::net::TcpListener;
    let main = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = main.local_addr().unwrap();
    let external = other.local_addr().unwrap();
    let (title, requests) = super::modules::serve_listeners(
        "/",
        "127.0.0.1",
        vec![main, other],
        None,
        move |path, _, _, _| match path {
            "/" => (
                "200 OK".into(),
                "text/html".into(),
                br#"<!doctype html><title>waiting</title>
        <img id="raw" src="/cross"><img id="ok" src="/local">
        <script>
        window.onload=async ()=>{
            const g=new OffscreenCanvas(1,1).getContext('2d');
            let log=[];
            for(const id of ["ok","raw"]) {
                const el=document.getElementById(id);
                log.push(el.naturalWidth);
                try{g.drawImage(el,0,0);log.push(g.getImageData(0,0,1,1).data[3]);}
                catch(e){log.push(e.name)}
            }
            const el=new Image();
            el.src="/go";
            try{await el.decode();log.push("unexpected")}catch(e){log.push(e.name)}
            document.title=log.join(" ");
        };
        </script>"#
                    .to_vec(),
            ),
            "/go" => (
                format!("302 Found\r\nLocation: http://{external}/private.png"),
                "text/plain".into(),
                vec![],
            ),
            "/cross" => (
                format!("302 Found\r\nLocation: http://{external}/back"),
                "text/plain".into(),
                vec![],
            ),
            "/back" => (
                format!("302 Found\r\nLocation: http://{origin}/returned.png"),
                "text/plain".into(),
                vec![],
            ),
            "/local" => (
                "302 Found\r\nLocation: /allowed.png".into(),
                "text/plain".into(),
                vec![],
            ),
            "/allowed.png" | "/returned.png" | "/private.png" => (
                "200 OK".into(),
                "image/png".into(),
                include_bytes!("../../script/tests/upstream/images/green-16x16.png").to_vec(),
            ),
            _ => panic!("{path}"),
        },
        |_, _| false,
    );
    let mut requests = requests;
    requests.sort();
    assert_eq!(
        requests,
        [
            "/",
            "/allowed.png",
            "/back",
            "/cross",
            "/go",
            "/local",
            "/returned.png"
        ]
    );
    assert_eq!(title, "16 255 16 SecurityError EncodingError");
}

fn screenshot(path: &std::path::Path, name: &str) -> Vec<u8> {
    screenshot_at(path, name, 500)
}

fn screenshot_at(path: &std::path::Path, name: &str, ms: u32) -> Vec<u8> {
    use std::{io::BufReader, process::Command};
    let png = std::env::temp_dir().join(format!("{name}-{}.png", std::process::id()));
    let result = Command::new(super::binary())
        .args([
            "--width=640",
            "--height=500",
            &format!("--virtual-time-budget={ms}"),
            "--file",
        ])
        .arg(path)
        .arg("--screenshot")
        .arg(&png)
        .env("PATH", "")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    assert!(
        result.status.success() && result.stderr.is_empty(),
        "{result:?}"
    );
    let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&png).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (640, 500, png::ColorType::Rgba)
    );
    fs::remove_file(png).unwrap();
    pixels
}

#[test]
fn bitmap_renderer_reftests() {
    let base = format!(
        "{ROOT}/html/canvas/element/manual/imagebitmap/imageBitmapRendering-transferFromImageBitmap"
    );
    let mut normal = None;
    for suffix in ["", "-flipped"] {
        let actual = screenshot(format!("{base}{suffix}.html").as_ref(), "actual");
        let expected = screenshot(format!("{base}{suffix}-expected.html").as_ref(), "expected");
        for color in [[255, 0, 0, 255], [0, 128, 0, 255], [0, 0, 255, 255]] {
            assert!(
                expected
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| **p == color)
                    .count()
                    > 21500,
                "missing {color:?}"
            );
        }
        assert_eq!(
            actual.iter().zip(&expected).position(|(x, y)| x != y),
            None,
            "{suffix}"
        );
        if let Some(first) = &normal {
            assert!(&actual != first, "flipY should change the frame");
        } else {
            normal = Some(actual);
        }
    }
}

#[test]
fn connected_image_and_bitmap_pixels() {
    let file = std::env::temp_dir().join(format!("picture-{}.html", std::process::id()));
    fs::write(
        &file,
        r#"<!doctype html><style>body{margin:0}img,canvas{display:block}</style>
    <body><script>
    const src=document.createElement("canvas");src.width=200;src.height=70;
    const ctx=src.getContext("2d");ctx.fillStyle="red";ctx.fillRect(0,0,200,70);
    const img=new Image();img.src=src.toDataURL();document.body.appendChild(img);
    img.decode().then(async()=>{
        const el=document.createElement("canvas");el.width=200;el.height=70;
        document.body.appendChild(el);
        el.getContext("bitmaprenderer").transferFromImageBitmap(await createImageBitmap(img));
    });
    </script>"#,
    )
    .unwrap();
    let pixels = screenshot(&file, "picture");
    fs::remove_file(file).unwrap();
    for (x, y, expected) in [
        (50, 10, [255, 0, 0]),
        (50, 120, [255, 0, 0]),
        (50, 145, [255, 255, 255]),
        (205, 10, [255, 255, 255]),
    ] {
        let start = 4 * (y * 640 + x);
        assert_eq!(&pixels[start..start + 3], &expected, "at ({x},{y})");
    }
}

#[test]
fn parser_image_is_ready_for_canvas() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let data = BASE64_STANDARD.encode(include_bytes!(
        "../../script/tests/upstream/images/green-16x16.png"
    ));
    let page = format!(
        r#"<!doctype html><title>waiting</title>
    <img id="tile" width="8" height="8" src="data:image/png;base64,{data}">
    <script>
    const img=document.getElementById("tile");
    window.onload=async()=>{{
        await img.decode();
        const b=await createImageBitmap(img);
        const g=new OffscreenCanvas(1,1).getContext("2d");
        g.drawImage(b,0,0);
        document.title=[img.complete,img.width,img.naturalWidth,b.width,g.getImageData(0,0,1,1).data[3]].join("-");
    }};
    </script>"#
    );
    let text = super::parser::run("parser-picture", &page);
    assert!(text.contains("true-8-16-16-255"), "{text}");
}

#[test]
fn gradient_element() {
    generated("fill-and-stroke-styles", "2d.gradient.", 53);
}
#[test]
fn gradient_offscreen() {
    group(
        "/html/canvas/offscreen/fill-and-stroke-styles",
        "2d.gradient.",
        51,
    );
}

#[test]
fn gradient_state_and_geometry() {
    let results = run(vec![
        r##"
    const surface=()=>new OffscreenCanvas(8,4).getContext("2d");
    const pixel=(ctx,x,y)=>ctx.getImageData(x,y,1,1).data;
    const red=[255,0,0,255],blue=[0,0,255,255],empty=[0,0,0,0];
    test(()=>{
        const c=surface(),g=c.createLinearGradient(.5,0,6.5,0);
        assert_equals(g.addColorStop.length,2);
        assert_throws_js(TypeError,()=>new CanvasGradient());
        assert_throws_js(TypeError,()=>CanvasGradient.prototype.addColorStop.call(c,0,'red'));
        assert_throws_dom("DataCloneError",()=>structuredClone(g));
        const calls=[];
        assert_throws_dom("IndexSizeError",()=>g.addColorStop(
            {valueOf(){calls.push('offset');return -1;}},
            {toString(){calls.push('color');return 'invalid';}}));
        assert_throws_js(TypeError,()=>g.addColorStop(NaN,{toString(){calls.push('extra');}}));
        assert_array_equals(calls,["offset","color"]);
        assert_throws_dom("IndexSizeError",()=>c.createRadialGradient(0,0,-1e-80,0,0,1));
        assert_throws_js(TypeError,()=>c.createRadialGradient(0,0,-1,0,0,Infinity));
        assert_throws_js(TypeError,()=>c.createLinearGradient(0,0,1));
        g.addColorStop(1,{toString(){g.addColorStop(0,"red");return "blue";}});
        c.fillStyle=g;c.strokeStyle=g;
        c.fillRect(0,0,8,1);c.save();
        c.fillStyle="black";c.strokeStyle="white";
        g.addColorStop(.5,"red");g.addColorStop(.5,"blue");
        c.restore();
        assert_equals(c.fillStyle,g);assert_equals(c.strokeStyle,g);
        c.fillRect(0,1,8,1);
        assert_approx_equals(pixel(c,3,0)[2],128,1);
        assert_array_equals(pixel(c,2,1),red);
        assert_array_equals(pixel(c,3,1),blue);
        c.lineWidth=2;c.strokeRect(1,3,6,2);
        assert_array_equals(pixel(c,1,2),red);
        assert_array_equals(pixel(c,6,2),blue);
        c.canvas.width=8;
        assert_equals(c.fillStyle,"#000000");
        assert_equals(c.strokeStyle,"#000000");
    },"Conversions, live stops, saved references, stroke and reset");
    test(()=>{
        const c=surface(),g=c.createLinearGradient(.5,0,2.5,0);
        g.addColorStop(0,"red");g.addColorStop(1,"blue");
        c.beginPath();c.rect(1,0,5,3);c.translate(2,0);c.fillStyle=g;c.fill();
        assert_array_equals(pixel(c,0,1),empty);
        assert_array_equals(pixel(c,2,1),red);assert_array_equals(pixel(c,4,1),blue);
        assert_array_equals(pixel(c,6,1),empty);
        c.globalCompositeOperation="copy";c.fillStyle=c.createLinearGradient(0,0,0,0);
        c.fillRect(0,0,1,1);
        assert_array_equals(pixel(c,2,1),empty);
    },"Sample paths in fill-time user space and composite transparent gradients");
    test(()=>{
        const c=surface(),g=c.createRadialGradient(1.5,1.5,1,5.5,1.5,1);
        g.addColorStop(0,"black");g.addColorStop(1,"white");
        c.fillStyle=g;c.fillRect(0,0,8,4);
        assert_equals(pixel(c,1,1)[0],64);
        assert_equals(pixel(c,3,1)[0],191);
        assert_array_equals(pixel(c,2,3),empty);
        const cone=c.createRadialGradient(.5,.5,0,4.5,.5,2);
        cone.addColorStop(0,"black");cone.addColorStop(1,"white");
        c.fillStyle=cone;c.fillRect(0,0,8,4);
        assert_approx_equals(pixel(c,1,0)[0],128,1);
        assert_equals(pixel(c,4,0)[0],255);
        assert_array_equals(pixel(c,1,3),empty);
    },"Choose the later positive-radius circle and exclude uncovered points");
    test(()=>{
        const c=surface();
        for(const [turn,x,y] of [[0,3,2],[1,2,3],[2,1,2],[3,2,1],[-1,2,1],[4,3,2]]){
            const g=c.createConicGradient(turn*Math.PI/2,2.5,2.5);
            g.addColorStop(0,"red");g.addColorStop(1,"blue");
            c.fillStyle=g;c.fillRect(0,0,8,4);
            assert_array_equals(pixel(c,x,y),red);
            assert_array_equals(pixel(c,2,2),red);
        }
    },"Conic seam and center select the first stop at exact quarter turns");
    test(()=>{
        const c=surface(),g=c.createLinearGradient(0,0,1,0);
        g.addColorStop(0,"rgba(255,0,0,0)");g.addColorStop(1,"blue");
        c.fillStyle=g;c.globalAlpha=.5;c.fillRect(0,0,1,1);
        const p=pixel(c,0,0);assert_approx_equals(p[0],128,1);assert_approx_equals(p[2],128,1);
        assert_equals(p[3],64);
        c.fillStyle="color-mix(in srgb, red 25%, blue 75%)";
        assert_equals(c.fillStyle,"#4000bf");
        c.fillStyle="rgb(from blue b r g)";
        assert_equals(c.fillStyle,"#ff0000");
        c.fillStyle="color-mix(in srgb, red 0%, blue 0%)";
        assert_equals(c.fillStyle,"#ff0000");
    },"Interpolate unpremultiplied stops before global alpha and preserve invalid assignments");
    "##
        .into(),
    ]);
    assert_eq!(results, json!({"status":0,"count":5,"failures":[]}));
}

#[test]
fn orbit_palette() {
    let html = include_str!("../../examples/orbit.html").replace(
        "</html>",
        r#"<script>
    const sample=()=>view.getImageData(373,170,1,1).data.join(",");
    const amber=sample();
    el("jade").click();
    const jade=sample();
    el("amber").click();
    if(amber!==jade && amber===sample())document.title="orbit-cache-ok";
    </script></html>"#,
    );
    let text = super::parser::run("orbit", &html);
    assert!(
        text.contains("orbit-cache-ok") && text.contains("호박색 고리"),
        "{text}"
    );
}

#[test]
fn pattern_element() {
    generated("fill-and-stroke-styles", "2d.pattern.", 52);
}
#[test]
fn pattern_offscreen() {
    group(
        "/html/canvas/offscreen/fill-and-stroke-styles",
        "2d.pattern.",
        40,
    );
}

#[test]
fn pattern_transform_and_sampling() {
    let results=run(vec![r#"
    const surface=(w=8,h=6)=>new OffscreenCanvas(w,h).getContext('2d');
    const pixel=(ctx,x,y)=>ctx.getImageData(x,y,1,1).data;
    const red=[255,0,0,255],blue=[0,0,255,255],empty=[0,0,0,0];
    function stripes(){
        const src=surface(2,1);
        src.fillStyle='red';src.fillRect(0,0,1,1);
        src.fillStyle='blue';src.fillRect(1,0,1,1);
        return src.canvas;
    }
    test(()=>{
        const c=surface(),s=stripes();
        const p=c.createPattern(s,'repeat');
        assert_throws_js(TypeError,()=>new CanvasPattern());
        assert_throws_js(TypeError,()=>CanvasPattern.prototype.setTransform.call(c));
        assert_throws_js(TypeError,()=>c.createPattern(s));
        assert_throws_js(TypeError,()=>c.createPattern(new ImageData(1,1),'repeat'));
        assert_throws_dom('DataCloneError',()=>structuredClone(p));
        assert_throws_dom('InvalidStateError',()=>c.createPattern(s,{toString(){s.width=0;return 'bad'}}));
        const svg='http://www.w3.org/2000/svg';
        const image=document.createElementNS(svg,'svg:image').cloneNode();
        assert_equals(image.namespaceURI,svg);
        assert_equals(image.localName,'image');
        assert_equals(c.createPattern(image,'repeat'),null);
        assert_throws_js(TypeError,()=>c.createPattern(document.createElementNS(svg,'CANVAS'),'repeat'));
    },"Validate source after argument conversion and preserve SVG namespace on clones");
    test(()=>{
        const c=surface(),p=c.createPattern(stripes(),'repeat');
        c.fillStyle=p;c.strokeStyle=p;c.save();
        c.fillStyle='white';c.strokeStyle='white';
        const m=new DOMMatrix([1,0,0,1,0,0]).translateSelf(1,0);
        assert_equals(m.m41,1);
        p.setTransform(m); m.m41=0;
        c.restore();
        assert_equals(c.fillStyle,p);assert_equals(c.strokeStyle,p);
        c.fillRect(0,0,8,1);
        assert_array_equals(pixel(c,0,0),blue);
        assert_array_equals(pixel(c,1,0),red);
        c.lineWidth=2;c.strokeRect(1,2,6,3);
        assert_array_equals(pixel(c,0,2),blue);
        p.setTransform();c.fillRect(0,3,8,1);
        assert_array_equals(pixel(c,0,3),red);
        c.clearRect(0,4,8,1);p.setTransform({a:0});c.fillRect(0,4,8,1);
        assert_array_equals(pixel(c,4,4),empty);
    },"Saved styles retain the pattern, setTransform copies its matrix and resets on omission");
    test(()=>{
        const c=surface(),s=stripes(),p=c.createPattern(s,'repeat-x');
        const keys=[];
        const input=new Proxy({e:2,m41:2,f:1},{get(o,k){keys.push(k);return o[k]}});
        p.setTransform(input);
        assert_array_equals(keys,['a','b','c','d','e','f','m11','m12','m21','m22','m41','m42']);
        assert_throws_js(TypeError,()=>p.setTransform({f:1,m42:2}));
        assert_throws_js(TypeError,()=>p.setTransform(3));
        c.fillStyle=p;c.rect(0,0,8,6);c.setTransform({e:1,m42:2});
        const copy=c.getTransform();
        assert_true(copy instanceof DOMMatrix);assert_equals(copy.m42,2);
        copy.e=7;assert_equals(c.getTransform().e,1);
        c.fill();
        assert_array_equals(pixel(c,0,3),blue);
        assert_array_equals(pixel(c,3,3),red);
        assert_array_equals(pixel(c,0,2),empty);
        p.setTransform({a:NaN,m11:NaN});
    },"Read the whole dictionary once, reject conflicts atomically and compose at fill time");
    test(()=>{
        const c=surface(),s=stripes();
        const p=c.createPattern(s,'repeat');
        p.setTransform({e:.5});
        c.fillStyle=p;c.fillRect(0,0,8,1);
        assert_array_equals(pixel(c,0,0),[128,0,128,255]);
        const q=c.createPattern(s,'no-repeat');
        q.setTransform({e:.5,f:1});
        c.fillStyle=q;c.fillRect(0,1,8,1);
        assert_array_equals(pixel(c,0,1),[255,0,0,128]);
        assert_array_equals(pixel(c,2,1),[0,0,255,128]);
        c.imageSmoothingEnabled=false;
        p.setTransform(new DOMMatrix().scale(2));
        c.fillStyle=p;c.fillRect(0,2,8,1);
        for(let x=0;x<8;x++)assert_array_equals(pixel(c,x,2),x%4<2?red:blue);
    },"Interpolate across seams and fade to transparent on non-repeating axes");
    test(()=>{
        const c=surface();
        c.fillStyle=c.createPattern(stripes(),'repeat');
        assert_throws_dom('IndexSizeError',()=>c.arc(0,0,-1,0,1));
        c.arc(3,3,2,0,2*Math.PI,true);c.fill();
        assert_array_equals(pixel(c,3,3),blue);
        assert_array_equals(pixel(c,0,0),empty);
        c.beginPath();c.arc(6,1,1,NaN,1);c.fill();
        assert_array_equals(pixel(c,6,1),empty);
    },"Fill a complete anticlockwise circle and ignore non-finite angles");
    promise_test(async()=>{
        const c=surface(),b=await createImageBitmap(stripes());
        const p=c.createPattern(b,'no-repeat');b.close();
        assert_throws_dom('InvalidStateError',()=>c.createPattern(b,'bad'));
        p.setTransform(new DOMMatrix().translate(2,1).rotate(90));
        c.fillStyle=p;c.fillRect(0,0,8,6);
        assert_array_equals(pixel(c,1,1),red);
        assert_array_equals(pixel(c,1,2),blue);
        assert_array_equals(pixel(c,2,2),empty);
    },"A rotated pattern keeps the bitmap after close");
    "#.into()]);
    assert_eq!(results, json!({"status":0,"count":6,"failures":[]}));
}
#[test]
fn tile_controls() {
    let html = include_str!("../../examples/tiles.html").replace(
        "</html>",
        r#"<script>
        const sample=()=>display.getImageData(320,180,72,1).data.join(",");
        const a=sample();
        el("diamond").click();const b=sample();
        el("detail").click();const c=sample();
        el("square").click();
        if(a!==b && b!==c && a!==c && sample()===a)document.title="tile-switch-ok";
    </script></html>"#,
    );
    let text = super::parser::run("tiles", &html);
    assert!(
        text.contains("tile-switch-ok") && text.contains("바둑판 배열"),
        "{text}"
    );
}

#[test]
fn pattern_axis_permutations() {
    let results=run(vec![r#"
    test(()=>{
        // A non-square tile gives each side of every seam a distinct color.
        const src=new OffscreenCanvas(3,2),t=src.getContext('2d');
        for(let i=0;i<6;i++){
            t.fillStyle='rgb('+(40*i+20)+',0,0)';
            t.fillRect(i%3,Math.floor(i/3),1,1);
        }
        const c=new OffscreenCanvas(12,8).getContext('2d');
        c.imageSmoothingEnabled=false;
        for(const mode of ['repeat','repeat-x','repeat-y','no-repeat']){
            const p=c.createPattern(src,mode);
            const rx=mode==='repeat'||mode==='repeat-x',ry=mode==='repeat'||mode==='repeat-y';
            for(let orientation=0;orientation<8;orientation++){
                const flipX=(orientation&1)?-1:1, flipY=(orientation&2)?-1:1;
                const swap=!!(orientation&4);
                for(const dx of [-5,0,4])for(const dy of [-3,0,2]){
                    const matrix=swap?[0,flipX,flipY,0,dx,dy]:[flipX,0,0,flipY,dx,dy];
                    p.setTransform(new DOMMatrix(matrix));
                    c.clearRect(0,0,12,8);c.fillStyle=p;c.fillRect(0,0,12,8);
                    const data=c.getImageData(0,0,12,8).data;
                    for(let y=0;y<8;y++)for(let x=0;x<12;x++){
                        const a=x-dx+.5,b=y-dy+.5;
                        const u=Math.floor(flipX*(swap?b:a)),v=Math.floor(flipY*(swap?a:b));
                        const valid=(rx||u>=0&&u<3)&&(ry||v>=0&&v<2);
                        const expected=valid?20+40*(((u%3+3)%3)+3*((v%2+2)%2)):0;
                        const i=4*(12*y+x);
                        if(data[i]!==expected || data[i+3]!==Number(valid)*255)
                            assert_unreached([mode,matrix,x,y,expected,data[i],data[i+3]].join(' '));
                    }
                }
            }
        }
    },"All signed axis permutations, translations and repeat modes agree on 27648 pixel centers");
    "#.into()]);
    assert_eq!(results, json!({"status":0,"count":1,"failures":[]}));
}

#[test]
fn path_element() {
    group("/html/canvas/element/path-objects", "2d.path.", 203)
}
#[test]
fn path_offscreen() {
    group("/html/canvas/offscreen/path-objects", "2d.path.", 204)
}
#[test]
fn path_element_lines() {
    group("/html/canvas/element/line-styles", "2d.line.", 33)
}
#[test]
fn path_offscreen_lines() {
    group("/html/canvas/offscreen/line-styles", "2d.line.", 33)
}
#[test]
fn path_clip_scale() {
    for scope in ["element", "offscreen"] {
        let base = format!("{ROOT}/html/canvas/{scope}/path-objects/2d.path.clip.scale");
        let actual = screenshot(format!("{base}.html").as_ref(), "clip");
        let expected = screenshot(format!("{base}-expected.html").as_ref(), "clip-reference");
        assert!(
            expected
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == [0, 128, 0, 255])
                .count()
                >= 39900
        );
        assert_eq!(
            actual.iter().zip(&expected).position(|(a, b)| a != b),
            None,
            "{scope}"
        );
    }
}
#[test]
fn path_composition() {
    let results=run(vec![r#"
    const context=()=>new OffscreenCanvas(80,60).getContext('2d');
    const pixel=(c,x,y)=>c.getImageData(x,y,1,1).data;
    const red=[255,0,0,255],blue=[0,0,255,255],empty=[0,0,0,0];
    test(()=>{
        const c=context(), p=new Path2D('m2 2h10v10h-10z');
        const q=new Path2D(p);
        p.addPath(p,new DOMMatrix().translate(20,0));
        p.addPath(q,{e:40});
        p.addPath(q,{e:60,f:Infinity});
        assert_throws_js(TypeError,()=>p.addPath(q,{e:5,m41:6}));
        assert_true(c.isPointInPath(p,25,5));
        assert_false(c.isPointInPath(q,25,5));
        c.rect(0,40,80,20);
        c.translate(2,2);c.fillStyle='red';c.fill(p);
        for(const x of [5,25,45])assert_array_equals(pixel(c,x,5),red);
        assert_array_equals(pixel(c,65,5),empty);
        c.fillStyle='blue';c.fill();
        assert_array_equals(pixel(c,1,41),blue);
        assert_array_equals(pixel(c,1,39),empty);
    },"Path2D copies, self-addition and transform-at-paint preserve the current path");
    test(()=>{
        const c=context();
        c.setLineDash([3,2,1]);c.lineDashOffset=-1;
        c.lineCap='square';c.lineJoin='round';c.miterLimit=2;c.save();
        c.setLineDash([]);c.lineDashOffset=3;c.lineCap='round';c.lineJoin='bevel';c.miterLimit=8;
        c.restore();
        for(const list of [[1,-1],[3,NaN],[Infinity,4]])c.setLineDash(list);
        c.getLineDash().push(9);
        assert_array_equals(c.getLineDash(),[3,2,1,3,2,1]);
        assert_equals(c.lineDashOffset,-1);assert_equals(c.lineCap,'square');
        assert_equals(c.lineJoin,'round');assert_equals(c.miterLimit,2);
        c.setLineDash([8,8]);c.lineDashOffset=0;c.lineCap='butt';c.lineWidth=4;
        const line=new Path2D('M0 10L80 10');
        c.strokeStyle='blue';c.stroke(line);
        for(const x of [4,12,20,28]){
            const inside=x%16<8;
            assert_equals(c.isPointInStroke(line,x,10),inside);
            assert_array_equals(pixel(c,x,10),inside?blue:empty);
        }
        c.lineDashOffset=8;
        assert_false(c.isPointInStroke(line,4,10));
        assert_true(c.isPointInStroke(line,12,10));
    },"Dash arrays, offset, caps, joins and miter limits survive save and restore");
    test(()=>{
        const c=context(),p=new Path2D();
        p.ellipse(40,30,20,5,Math.PI/2,0,2*Math.PI);
        assert_true(c.isPointInPath(p,40,46));
        assert_false(c.isPointInPath(p,52,30));
        const q=new Path2D('M10,30 C10,0 70,0 70,30 Q40,70 10,30 Z');
        c.clip(p);c.fillStyle='red';c.fill(q);
        assert_array_equals(pixel(c,40,30),red);
        assert_array_equals(pixel(c,55,30),empty);
        assert_true(c.isPointInPath(q,55,30));
        assert_throws_dom('IndexSizeError',()=>p.arcTo(1,1,0,0,-1));
        assert_throws_dom('IndexSizeError',()=>p.ellipse(0,0,1,-1,0,0,0));
        assert_throws_js(TypeError,()=>p.bezierCurveTo(1,2));
    },"Rotated ellipses clip cubic and quadratic fills without changing hit detection");
    test(()=>{
        const c=context(),p=new Path2D();
        const d=new DOMPoint(8,5);assert_equals(d.w,1);
        p.roundRect(0,0,40,30,[d,{x:5,y:6},4]);
        d.x=0;assert_false(c.isPointInPath(p,1,1));
        assert_true(c.isPointInPath(p,10,5));
        const calls=[];
        const corner={get x(){calls.push('x');p.rect(60,4,10,10);return 5},get y(){calls.push('y');return 4}};
        p.roundRect(0,40,30,10,corner);
        assert_array_equals(calls,['x','y']);
        assert_true(c.isPointInPath(p,65,8));
        assert_true(c.isPointInPath(p,10,45));
        assert_throws_js(RangeError,()=>p.roundRect(0,0,1,1,[]));
        assert_throws_js(RangeError,()=>p.roundRect(0,0,1,1,{x:-1}));
    },"RoundRect converts point dictionaries before mutating a reusable path");
    "#.into()]);
    assert_eq!(results, json!({"status":0,"count":4,"failures":[]}));
}

#[test]
fn whale_palette() {
    let html = include_str!("../../examples/whale.html").replace(
        "</html>",
        r#"<script>
        const sample=()=>screen2d.getImageData(80,90,10,1).data.join(",");
        const a=sample();
        el("night").click();const b=sample();
        el("dawn").click();const c=sample();
        el("dusk").click();
        if(a!==b && b!==c && a!==c && a===sample() &&
           screen2d.getImageData(286,193,1,1).data[0]<40)document.title="whale-controls-ok";
    </script></html>"#,
    );
    let text = super::parser::run("whale", &html);
    assert!(
        text.contains("whale-controls-ok") && text.contains("살구빛 수평선"),
        "{text}"
    );
}
#[test]
fn webfont_canvas_explicit_load_before_drawing() {
    // A separate control run must pass every original pixel assertion.
    canvas_document(UNUSED_FACE, 1, true);
}

#[test]
fn text_element() {
    generated("text", "2d.text.", 83);
}
#[test]
fn text_offscreen() {
    group("/html/canvas/offscreen/text", "2d.text.", 81);
}

#[test]
fn text_ink() {
    let result=run(vec![r##"
    const context=()=>new OffscreenCanvas(144,72).getContext("2d");
    function pixels(c){
        const p=c.getImageData(0,0,144,72).data;
        let l=144,r=0,t=72,b=0,count=0,partial=0,red=0,blue=0;
        for(let i=3;i<p.length;i+=4)if(p[i]){
            let x=(i>>2)%144,y=Math.floor((i>>2)/144);
            l=Math.min(l,x);r=Math.max(r,x+1);t=Math.min(t,y);b=Math.max(b,y+1);
            if(p[i]<255)partial++;
            if(p[i-3]>p[i-1])red++;
            if(p[i-3]<p[i-1])blue++;
            count++;
        }
        return {l,r,t,b,count,partial,red,blue};
    }
    test(()=>{
        const c=context();c.font="bold 42px sans-serif";c.textAlign="center";c.textBaseline="middle";
        const m=c.measureText("제주");
        assert_true(m instanceof TextMetrics);
        assert_throws_js(TypeError,()=>new TextMetrics());
        assert_throws_js(TypeError,()=>Object.getOwnPropertyDescriptor(TextMetrics.prototype,"width").get.call({}));
        assert_greater_than(m.width,65);
        assert_approx_equals(m.emHeightAscent+m.emHeightDescent,42,.01);
        assert_equals(m.emHeightAscent,m.emHeightDescent);
        c.fillText("제주",72,36);
        const p=pixels(c);
        assert_greater_than(p.partial,40);
        assert_approx_equals(p.l,72-m.actualBoundingBoxLeft,1.1);
        assert_approx_equals(p.r,72+m.actualBoundingBoxRight,1.1);
        assert_approx_equals(p.t,36-m.actualBoundingBoxAscent,1.1);
        assert_approx_equals(p.b,36+m.actualBoundingBoxDescent,1.1);
        c.font="10px monospace";
        assert_greater_than(m.width,c.measureText("제주").width);
    },"Korean ink bounds match the immutable TextMetrics snapshot");
    test(()=>{
        const c=context();c.font="38px serif";
        c.textAlign="right";c.translate(12,3);c.fillText("Montreal",100,48,68);
        const p=pixels(c);
        assert_greater_than(p.count,150);
        assert_between_inclusive(p.l,44,48);
        assert_between_inclusive(p.r,108,112);
        assert_equals(c.getTransform().a,1);assert_equals(c.getTransform().e,12);
        c.reset();c.font="44px sans-serif";c.beginPath();c.rect(42,0,60,72);c.clip();
        const grad=c.createLinearGradient(42,0,102,0);grad.addColorStop(0,"red");grad.addColorStop(1,"blue");
        c.strokeStyle=grad;c.lineWidth=2;c.strokeText("OOO",24,55);
        const q=pixels(c);
        assert_greater_than(q.red,25);assert_greater_than(q.blue,25);
        assert_greater_than_equal(q.l,42);assert_less_than_equal(q.r,102);
        assert_equals(c.getImageData(75,40,1,1).data[3],0);
    },"Horizontal fitting preserves the CTM and stroked text honors clips and gradients");
    test(()=>{
        const c=context();c.font="22px sans-serif";c.textBaseline="top";c.direction="rtl";c.wordSpacing="2px";
        c.save();c.textAlign="left";c.textBaseline="bottom";c.direction="ltr";c.font="10px serif";c.restore();
        const m=c.measureText("سلام");assert_equals(m.emHeightAscent,0);
        assert_greater_than(m.actualBoundingBoxLeft,20);assert_less_than(m.actualBoundingBoxRight,2);
        assert_less_than(m.width,["س","ل","ا","م"].reduce((sum,v)=>sum+c.measureText(v).width,0));
        c.fillText("سلام",114,10);const p=pixels(c);assert_greater_than(p.count,30);assert_less_than_equal(p.r,115);
        c.reset();assert_equals(c.font,"10px sans-serif");assert_equals(c.wordSpacing,"0px");
        assert_equals(c.direction,"inherit");assert_equals(pixels(c).count,0);
    },"Arabic joining and RTL start alignment survive save and restore");
    test(()=>{
        const canvas=document.createElement("canvas"),c=canvas.getContext("2d");
        const text={toString(){canvas.width=144;c.font="32px serif";canvas.setAttribute("dir","rtl");return "Ab";}};
        const m=c.measureText(text);
        assert_greater_than(m.actualBoundingBoxLeft,30);
        assert_equals(c.measureText("A\t\r\n\fB").width,c.measureText("A    B").width);
        assert_equals(c.measureText("\0").width,0);
        c.font={toString(){canvas.height=72;return "20px serif";}};
        assert_equals(c.font,"20px serif");assert_equals(c.textBaseline,"alphabetic");
        assert_throws_js(TypeError,()=>c.strokeText("X",1));
        c.fillText("A",32,40,Infinity);c.strokeText("A",32,40,0);
        assert_equals(pixels(c).count,0);
    },"Argument conversion can reset the canvas and change inherited direction");
    "##.into()]);
    assert_eq!(result, json!({"status":0,"count":4,"failures":[]}));
}
#[test]
fn text_postcard() {
    let html=include_str!("../../examples/jeju.html").replace("</html>",r#"<script>
    const sample=()=>g.getImageData(36,50,1,1).data.join(",");
    const a=sample();by("gold").click();const b=sample();by("moon").click();const c=sample();by("day").click();
    if(a!==b&&b!==c&&a!==c&&a===sample()&&g.measureText("제주").width>10)document.title="postcard-ok";
    </script></html>"#);
    let text = super::parser::run("postcard", &html);
    assert!(
        text.contains("postcard-ok") && text.contains("한라산 너머로"),
        "{text}"
    );
}

#[test]
fn webfont_upstream() {
    group("/css/css-font-loading", "", 17);
}
#[test]
fn webfont_binary_and_events() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let source = BASE64_STANDARD.encode(include_bytes!(
        "../../script/tests/upstream/fonts/CanvasTest.ttf"
    ));
    let result=run(vec![r#"
    const raw="__CANVAS_TTF__";
    const bytes=()=>Uint8Array.from(atob(raw),ch=>ch.charCodeAt(0));
    const context=()=>new OffscreenCanvas(160,60).getContext("2d");
    const fontURL="url(data:font/ttf;base64,"+raw+")";
    promise_test(async t=>{
        const set=document.fonts,c=context(),padded=new Uint8Array(bytes().length+8);
        padded.set(bytes(),4);
        const f=new FontFace("Trip",new DataView(padded.buffer,4,padded.length-8),
            {weight:"350 450",sizeAdjust:"125%",ascentOverride:"60%",descentOverride:"20%"});
        padded.fill(0);
        assert_equals(f.status,"loaded");
        assert_equals(await f.loaded,f);
        assert_equals(f.load(),f.loaded);
        assert_equals(set.add(f).add(f),set);assert_equals(set.size,1);
        c.font="40px Trip";
        const m=c.measureText("AA");
        assert_equals(m.width,100);assert_approx_equals(m.fontBoundingBoxAscent,30,.001);
        assert_approx_equals(m.fontBoundingBoxDescent,10,.001);
        assert_array_equals(await set.load("400 40px Trip"),[f]);
        assert_equals([...set.entries()][0][0],f);
        assert_array_equals([...set.values()],[f]);
        assert_true(set.delete(f));assert_false(set.delete(f));
        assert_not_equals(c.measureText("AA").width,100);
        assert_true(set.check("12px Unknown"));
        assert_throws_dom("SyntaxError",()=>set.check("bogus"));
        await promise_rejects_dom(t,"SyntaxError",set.load("5px"));
    },"Binary view snapshots, mutable membership and font metric overrides");
    promise_test(async t=>{
        const set=document.fonts,c=context();
        const a=new FontFace("Wide",fontURL,{weight:"300",sizeAdjust:"80%"});
        const b=new FontFace("Wide",fontURL,{weight:"500",unicodeRange:"U+0041"});
        const d=new FontFace("Wide",bytes(),{weight:"500",unicodeRange:"U+0042",sizeAdjust:"50%"});
        set.add(a).add(b).add(d);
        assert_false(set.check("20px Wide","A"));
        assert_true(set.check("20px Wide","B"));
        assert_array_equals(await set.load("20px Wide","A"),[b]);
        await set.ready;
        assert_equals(a.status,"unloaded");
        assert_true(set.check("20px Wide","AB"));
        c.font="20px Wide";
        assert_equals(c.measureText("ABA").width,50);
        c.font="300 20px Wide";
        c.measureText("A");
        assert_equals(a.status,"loading");await set.ready;
        assert_equals(c.measureText("A").width,16);
        set.clear();
    },"Weight search, Unicode ranges, on-demand loading and mixed-face shaping");
    promise_test(async t=>{
        const set=document.fonts,log=[];
        const good=new FontFace("Good",fontURL),bad=new FontFace("Bad","url(data:font/ttf;base64,AAAA)");
        const track=e=>{log.push(e.type+" "+e.fontfaces.map(f=>f.family).join(","));
            assert_true(e instanceof FontFaceSetLoadEvent);assert_true(Object.isFrozen(e.fontfaces));};
        set.onloading=track;set.onloadingdone=track;set.onloadingerror=track;
        const before=set.ready;set.add(good).add(bad);
        const p=good.load(), cycle=set.ready;
        assert_not_equals(before,cycle);
        const rejected=promise_rejects_dom(t,"NetworkError",bad.load());
        assert_equals(cycle,set.ready);assert_equals(set.status,"loading");
        assert_equals(await p,good);await rejected;assert_equals(await cycle,set);
        assert_array_equals(log,["loading ","loadingdone Good","loadingerror Bad"]);
        assert_equals(set.status,"loaded");
        set.onloading=set.onloadingdone=set.onloadingerror=null;set.clear();
    },"A single loading cycle settles both errors and successes and freezes the event lists");
    promise_test(async t=>{
        const set=document.fonts,face=new FontFace("Transit",fontURL);
        set.add(face);const load=face.load(),ready=set.ready;
        set.clear();assert_equals(set.size,0);
        await ready;assert_equals(await load,face);assert_equals(face.status,"loaded");
        const style=document.createElement("style");
        style.textContent='@font-face {font-family: "Route"; src:'+fontURL+';unicode-range:U+4??}';
        document.body.appendChild(style);
        assert_false(set.check("12px Route","Ж"));
        assert_equals([...set][0].status,"unloaded");
        await set.ready;
        const first=[...set][0];assert_equals(first.unicodeRange,"U+400-4FF");
        assert_false(set.delete(first));
        style.textContent='@font-face {font-family: "New Route"; src:'+fontURL+'}';
        assert_false(set.has(first));await set.ready;
        assert_equals([...set][0].family,"New Route");
        style.remove();assert_equals(set.size,0);
    },"Removing a pending face does not strand ready, CSS-connected membership follows style changes");
    "#.replace("__CANVAS_TTF__",&source)]);
    assert_eq!(result, json!({"status":0,"count":4,"failures":[]}));
}
#[test]
fn webfont_redirect_and_fallback() {
    use std::net::TcpListener;
    let main = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let external = other.local_addr().unwrap();
    let font = include_bytes!("../../script/tests/upstream/fonts/CanvasTest.ttf");
    let (title, requests) = super::modules::serve_listeners(
        "/page/index.html",
        "127.0.0.1",
        vec![main, other],
        None,
        move |path, _, _, _| match path {
            "/page/index.html" => (
                "200 OK".into(),
                "text/html".into(),
                br#"<!doctype html><base href="/assets/"><title>pending</title><script>
            (async()=>{
              const out=[];
              for (const path of ["cross","missing","malformed","ok"]){
                const face=new FontFace("Rail","url("+path+")");
                try {await face.load();out.push(face.status);}
                catch(e){out.push(e.name)}
              }
              const pair=new FontFace("Rail","url(missing), url(letters.ttf) format('truetype')");
              document.fonts.add(pair);await pair.load();
              const c=new OffscreenCanvas(1,1).getContext("2d");c.font="40px Rail";
              out.push(c.measureText("AA").width);document.title=out.join(" ");
            })()
            </script>"#
                    .to_vec(),
            ),
            "/assets/cross" => (
                format!("302 Found\r\nLocation: http://{external}/not-shared.ttf"),
                "text/plain".into(),
                vec![],
            ),
            "/assets/missing" => ("404 Not Found".into(), "font/ttf".into(), font.to_vec()),
            "/assets/malformed" => ("200 OK".into(), "font/ttf".into(), vec![0; 80]),
            "/assets/ok" => (
                "302 Found\r\nLocation: letters.ttf".into(),
                "text/plain".into(),
                vec![],
            ),
            "/assets/letters.ttf" => ("200 OK".into(), "font/ttf".into(), font.to_vec()),
            _ => panic!("unexpected font request {path}"),
        },
        |_, _| false,
    );
    assert_eq!(
        title, "NetworkError NetworkError NetworkError loaded 80",
        "{requests:?}"
    );
    assert!(!requests.iter().any(|s| s.contains("not-shared")));
}
#[test]
fn webfont_platform() {
    let html=include_str!("../../examples/platform.html").replace("</html>",r#"<script>
    display.loaded.then(()=>{
        const width=()=>{ctx.font='48px "Platform 52"';ctx.letterSpacing="0px";return ctx.measureText("08:12").width;};
        const sample=()=>ctx.getImageData(40,160,80,5).data.join(",");
        const a=sample();el("noon").click();const b=sample();el("late").click();const c=sample();
        el("morning").click();
        if(Math.abs(width()-114.624)<0.01 && a!==b && b!==c && a!==c && sample()===a)
            document.title="platform-ok";
    });
    </script></html>"#);
    let text = super::parser::run("platform", &html);
    assert!(
        text.contains("platform-ok") && text.contains("08:12 청해진행"),
        "{text}"
    );
}

#[test]
fn webfont_format_specifiers() {
    upstream("/css/css-fonts/format-specifiers-variations.html", 48);
}

#[test]
fn webfont_woff_rendering() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let encode =
        |name: &str| BASE64_STANDARD.encode(fs::read(format!("{ROOT}/fonts/{name}.woff")).unwrap());
    let result=run(vec![r#"
    const bytes=raw=>Uint8Array.from(atob(raw),ch=>ch.charCodeAt(0));
    const good="__PASS__", fallback="__FAIL__";
    const url=raw=>"url(data:font/woff;base64,"+raw+")";
    function draw(canvas,name) {
        canvas.width=160;canvas.height=72;
        const c=canvas.getContext("2d");c.font="64px "+name;
        assert_approx_equals(c.measureText("P").width,4708/32,.001);
        c.fillText("P",0,56);
        const data=c.getImageData(0,0,160,72).data;
        assert_true(data.some(n=>n>0));
        return data.join(",");
    }
    promise_test(async t=>{
        const a=new FontFace("Alpha",bytes(good));
        const b=new FontFace("Beta",url(fallback)+" format(svg), "+url(good)+" format(WoFF)");
        const d=new FontFace("Delta",bytes(fallback).buffer);
        for(const f of [a,b,d]){ document.fonts.add(f);await f.load(); }
        const ink=draw(document.createElement("canvas"),"Alpha");
        assert_equals(draw(new OffscreenCanvas(1,1),"Beta"),ink);
        assert_not_equals(draw(new OffscreenCanvas(1,1),"Delta"),ink);
    },"The same WOFF glyph paints identically from a view and a URL and differs from the fallback glyph");
    promise_test(async t=>{
        const truncated=bytes(good).slice(0,-1);
        const face=new FontFace("Bad",truncated);
        await promise_rejects_dom(t,"SyntaxError",face.loaded);
        const broken=url(btoa(String.fromCharCode(...truncated)));
        await promise_rejects_dom(t,"NetworkError",new FontFace("Missing",broken).load());
        const f=new FontFace("Valid",broken+", "+url(good)+" format('woff')");
        assert_equals(await f.load(),f);
        assert_equals(f.status,"loaded");
    },"Broken WOFF data rejects with the appropriate exception or tries the next source");
    "#.replace("__PASS__",&encode("pass")).replace("__FAIL__",&encode("fail"))]);
    assert_eq!(result, json!({"status":0,"count":2,"failures":[]}));
}

#[test]
fn webfont_woff_source_order() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| {
        match path {
        "/index.html"=>("200 OK".into(),"text/html".into(),br#"<!doctype html>
        <style>@font-face{font-family: Route;
        src:url(old.EOT),url(unused) format('unsupported'),url(skip) format(woff,ttf),
            url(other) format(woff-variations), url(broken.woff), url(pass.woff) format("woff-variations"),url(last.woff);}
        </style><title>pending</title><script>
        document.fonts.load("64px Route","P").then(faces=>{
          const c=document.createElement("canvas").getContext("2d");
          c.font="64px Route";document.title=faces[0].status+" "+c.measureText("P").width;
        });
        </script>"#.to_vec()),
        "/broken.woff"=>("200 OK".into(),"font/woff".into(),b"wOFF".to_vec()),
        "/pass.woff"=>("200 OK".into(),"font/woff".into(),fs::read(format!("{ROOT}/fonts/pass.woff")).unwrap()),
        _=>panic!("unexpected request {path}"),
    }
    });
    assert_eq!(title, "loaded 147.125", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/broken.woff", "/pass.woff"]);
}

#[test]
fn webfont_woff2_http_and_metrics() {
    let page = r#"<!doctype html>
<style>@font-face{font-family:Square;src:url(bad.woff2) format(woff2),url(metrics.woff2) format("woff2"),url(last.woff2)}</style>
<title>pending</title><canvas width="96" height="48"></canvas>
<script>
(async()=>{
    const [face]=await document.fonts.load("32px Square","AA");
    const c=document.querySelector("canvas").getContext("2d");
    c.font="32px Square";c.textBaseline="top";c.fillText("AA",0,0);
    const m=c.measureText("AA");
    document.title=[face.status,m.width,c.getImageData(8,10,1,1).data[3],c.getImageData(72,10,1,1).data[3]].join(" ");
})();
</script>"#;
    let (title, requests) = serve_raw("/index.html", move |path, _, _, _| {
        let mut font = fs::read("script/tests/woff2/Ahem-metrics.woff2").unwrap();
        match path {
            "/index.html" => {
                return (
                    "200 OK".into(),
                    "text/html".into(),
                    page.as_bytes().to_vec(),
                );
            }
            "/bad.woff2" => font[20..24].fill(0),
            "/metrics.woff2" => (),
            _ => panic!("unexpected request {path}"),
        }
        ("200 OK".into(), "font/woff2".into(), font)
    });
    assert_eq!(title, "loaded 64 255 0", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/bad.woff2", "/metrics.woff2"]);
}

#[test]
fn webfont_woff2_binary_equivalence() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let encode =
        |path: &str| BASE64_STANDARD.encode(fs::read(format!("script/tests/{path}")).unwrap());
    let source=r#"
    const fontBytes=s=>Uint8Array.from(atob(s),ch=>ch.charCodeAt(0));
    const compare=(raw,packed,sample)=>{
        const ctx=new OffscreenCanvas(120,48).getContext("2d");
        const render=(family,bytes)=>{
            const face=new FontFace(family,bytes);
            assert_equals(face.status,"loaded");
            document.fonts.add(face);
            ctx.clearRect(0,0,120,48);ctx.font="32px "+family;
            ctx.fillText(sample,4,32);
            const pixels=ctx.getImageData(0,0,120,48).data;
            const width=ctx.measureText(sample).width;
            document.fonts.delete(face);
            assert_true(pixels.some(x=>x>0));
            return [width,pixels.join(",")];
        };
        assert_array_equals(render("Original",fontBytes(raw)),render("Compressed",fontBytes(packed).buffer));
    };
    test(()=>compare("__TTF__","__CANVAS_COLLECTION__","AB"),"WOFF2 selects CanvasTest at index zero");
    test(()=>compare("__AHEM__","__TTC__","AA"),"TTC selects Ahem at index zero");
    test(()=>compare("__AHEM__","__AHEM_COLLECTION__","AA"),"WOFF2 selects Ahem at index zero");
    test(()=>compare("__TTF__","__GLYF__","AB"),"Transformed TrueType outlines");
    test(()=>compare("__TTF__","__RAW__","AB"),"Untransformed TrueType tables");
    test(()=>compare("__OTF__","__CFF__","Cafe"),"OpenType CFF outlines");
    promise_test(async t=>{
        const data=fontBytes("__GLYF__");
        new DataView(data.buffer).setUint32(16,4000001);
        const f=new FontFace("Oversize",data);
        assert_equals(f.status,"error");
        await promise_rejects_dom(t,"SyntaxError",f.load());
    },"FontFace rejects a WOFF2 header exceeding the size limit");
    "#.replace("__TTF__",&encode("upstream/fonts/CanvasTest.ttf"))
    .replace("__AHEM__",&encode("upstream/fonts/Ahem.ttf"))
    .replace("__TTC__",&encode("collections/Ahem-first.ttc"))
    .replace("__AHEM_COLLECTION__",&encode("collections/Ahem-first.woff2"))
    .replace("__CANVAS_COLLECTION__",&encode("collections/Canvas-first.woff2"))
    .replace("__GLYF__",&encode("woff2/CanvasTest.woff2"))
    .replace("__RAW__",&encode("woff2/CanvasTest-raw.woff2"))
    .replace("__OTF__",&encode("upstream/css/css-font-loading/resources/Rochester.otf"))
    .replace("__CFF__",&encode("woff2/Rochester.woff2"));
    let result = run(vec![source]);
    assert_eq!(result, json!({"status":0,"count":7,"failures":[]}));
}

#[test]
fn webfont_collection_fallback_after_invalid_sibling() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
        <title>pending</title><style>
        @supports font-format(collection) {
            @font-face {font-family:Square;src:url(broken.ttc) format(collection),
            url(face.woff2) format("collection"),url(unused.woff2)}
        }</style><script>
        document.fonts.load("32px Square","AA").then(faces=>{
            const ctx=new OffscreenCanvas(1,1).getContext("2d");
            ctx.font="32px Square";
            document.title=[faces.length,ctx.measureText("AA").width,
                CSS.supports("font-format(collection)"),
                CSS.supports("font-format(collection-variations)")].join(" ");
        });
        </script>"#
                .to_vec(),
        ),
        "/broken.ttc" => {
            let mut bytes =
                include_bytes!("../../script/tests/collections/Ahem-first.ttc").to_vec();
            bytes[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
            ("200 OK".into(), "font/collection".into(), bytes)
        }
        "/face.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/collections/Ahem-first.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "1 64 true false", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/broken.ttc", "/face.woff2"]);
}

#[test]
fn webfont_axes_selection() {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let source = BASE64_STANDARD.encode(include_bytes!(
        "../../script/tests/upstream/fonts/CanvasTest.ttf"
    ));
    let result = run(vec![
        r#"
    const url="url(data:font/ttf;base64,__CANVAS_TTF__)";
    const set=document.fonts;
    const add=(family,d)=>{
        const face=new FontFace(family,url,d);
        set.add(face);
        return face;
    };
    promise_test(async t=>{
        const narrow=add("Width",{stretch:"80% 70%",style:"italic",weight:"700",sizeAdjust:"50%"});
        const regular=add("Width",{});
        const wide=add("Width",{stretch:"expanded",sizeAdjust:"150%"});
        assert_array_equals(await set.load("condensed 32px Width","A"),[narrow]);
        assert_false(set.check("32px Width","A"));
        assert_array_equals(await set.load("32px Width","A"),[regular]);
        assert_array_equals(await set.load("semi-expanded 32px Width","A"),[wide]);
        const ctx=new OffscreenCanvas(120,60).getContext("2d");
        ctx.font="condensed 32px Width";
        assert_equals(ctx.measureText("A").width,16);
        ctx.save();
        ctx.fontStretch="expanded";
        assert_equals(ctx.measureText("A").width,48);
        ctx.restore();
        assert_equals(ctx.measureText("A").width,16);
        ctx.fontStretch="normal";
        assert_equals(ctx.measureText("A").width,32);
        narrow.stretch="ultra-expanded";
        assert_array_equals(await set.load("condensed 32px Width","A"),[regular]);
    },"Width precedes style and weight, with live Canvas fontStretch");
    promise_test(async t=>{
        const positive=add("Slope",{style:"oblique 10deg 5deg",weight:"700",sizeAdjust:"50%"});
        const negative=add("Slope",{style:"oblique -15deg -5deg",sizeAdjust:"150%"});
        const italic=add("Slope",{style:"italic"});
        const normal=add("Slope",{});
        assert_array_equals(await set.load("oblique 8deg 32px Slope"),[positive]);
        assert_array_equals(await set.load("oblique -10grad 32px Slope"),[negative]);
        assert_array_equals(await set.load("oblique 32px Slope"),[italic]);
        assert_array_equals(await set.load("oblique 0deg 32px Slope"),[normal]);
        const ctx=new OffscreenCanvas(120,60).getContext("2d");
        ctx.font="oblique -0.025turn 32px Slope";
        assert_equals(ctx.measureText("A").width,48);
        assert_equals(ctx.font,"32px Slope");
        ctx.font="oblique 91deg 32px Slope";
        assert_equals(ctx.measureText("A").width,48);
        ctx.font="oblique 0.14rad 32px Slope";
        assert_equals(ctx.measureText("A").width,16);
        assert_throws_dom("SyntaxError",()=>positive.style="oblique 10deg 91deg");
        assert_equals(positive.style,"oblique 10deg 5deg");
    },"Signed oblique ranges precede weight, invalid setters retain previous values");
    promise_test(async t=>{
        const a=add("Quarter",{weight:"425.25 425.5"});
        const b=add("Quarter",{weight:"425.75"});
        assert_array_equals(await set.load("425.74 32px Quarter"),[a]);
        assert_array_equals(await set.load("425.75 32px Quarter"),[b]);
        assert_throws_dom("SyntaxError",()=>a.stretch="100% -1%");
        assert_throws_dom("SyntaxError",()=>a.stretch="50% 70% 90%");
        assert_throws_dom("SyntaxError",()=>a.weight="500 501 502");
    },"Quarter-step weights and descriptor range checks");
    "#
        .replace("__CANVAS_TTF__", &source),
    ]);
    assert_eq!(result, json!({"status":0,"count":3,"failures":[]}));
}

#[test]
fn webfont_axes_computed_style_request() {
    let page = r#"<!doctype html><title>pending</title>
    <style>
    @font-face {font-family:Pick;src:url(wrong-width);font-style:oblique -8deg;font-weight:425.5}
    @font-face {font-family:Pick;src:url(wrong-slope);font-stretch:75% 80%;font-style:oblique 8deg;font-weight:425.5}
    @font-face {font-family:Pick;src:url(wrong-weight);font-stretch:75% 80%;font-style:oblique -10deg -5deg;font-weight:425}
    @font-face {font-family:Pick;src:url(selected);font-stretch:75% 80%;font-style:oblique -10deg -5deg;font-weight:425.5}
    div {font-family:Pick;font-stretch:78%;font-style:oblique -8deg;font-weight:425.5}
    </style><div>A</div><script>
    document.fonts.onloadingdone=()=>document.title=Array.from(document.fonts,f=>f.status).join(",");
    </script>"#;
    let (title, requests) = serve_raw("/index.html", move |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            page.as_bytes().to_vec(),
        ),
        "/selected" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "unloaded,unloaded,unloaded,loaded", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/selected"]);
}

#[test]
fn webfont_ready_waits_for_load_and_only_used_faces() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
        <title>pending</title>
        <link rel=stylesheet href="/style.css">
        <script>
        const set=document.fonts, log=[], ready=set.ready;
        const initial=[ready===set.ready,set.status];
        addEventListener("load",()=>log.push("load"));
        set.onloadingdone=e=>log.push("done"+e.fontfaces.length);
        ready.then(value=>{
            const c=new OffscreenCanvas(128,64).getContext("2d");
            c.font="32px Pick";
            document.title=[...initial,...log,value===set,ready===set.ready,
                set.status,c.measureText("AA").width,...Array.from(set,f=>f.status)].join(" ");
        });
        </script>
        <body><div>AA</div><aside>BB</aside>"#
                .to_vec(),
        ),
        "/style.css" => (
            "200 OK".into(),
            "text/css".into(),
            br#"
        @font-face{font-family:Pick;src:url(used.woff2);unicode-range:U+0041}
        @font-face{font-family:Pick;src:url(ignored.woff2);unicode-range:U+0042}
        @font-face{font-family:Other;src:url(other.ttf)}
        body{font:32px Pick}aside{display:none}"#
                .to_vec(),
        ),
        "/used.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        title, "true loaded load done1 true true loaded 64 loaded unloaded unloaded",
        "{requests:?}"
    );
    assert_eq!(requests, ["/index.html", "/style.css", "/used.woff2"]);
}

#[test]
fn webfont_ready_after_dom_edits_starts_a_new_cycle() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
        <title>pending</title><style>
        @font-face{font-family:Dynamic;src:url(active.ttf)}
        @font-face{font-family:Unused;src:url(inactive.ttf)}
        .show {font:20px Dynamic}</style>
        <body><div id=box>AA</div><script>
        const set=document.fonts, log=[];
        set.onloading=()=>log.push("start");
        set.onloadingdone=e=>log.push("done"+e.fontfaces.length);
        addEventListener("load",()=>log.push("load"));
        (async()=>{
            const a=set.ready;
            await a;
            log.push(set.status,a===set.ready);
            const el=document.createElement("span");
            el.textContent="A";
            el.className="show";
            document.querySelector('#box').appendChild(el);
            let reads=0;
            Object.defineProperty(el.style,"color",{enumerable:true,configurable:true,
                get(){reads++;return "red"}});
            const b=set.ready;
            log.push(b!==a,b===set.ready,set.status,reads);
            delete el.style.color;
            const v=await b;
            log.push(v===set,el===document.querySelector(".show"),set.status);
            el.remove();
            log.push(b===set.ready);
            document.title=log.join(" ");
        })();
        </script>"#
                .to_vec(),
        ),
        "/active.ttf" => (
            "200 OK".into(),
            "font/ttf".into(),
            include_bytes!("../../script/tests/upstream/fonts/Ahem.ttf").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        title, "load loaded true true true loading 0 start done1 true true loaded true",
        "{requests:?}"
    );
    assert_eq!(requests, ["/index.html", "/active.ttf"]);
}

#[test]
fn webfont_ready_rechecks_layout_before_loadingdone() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
        <title>pending</title>
        <style>@font-face{font-family:First;src:url(first.woff2)}
        @font-face{font-family:Next;src:url(next.woff2)}
        @font-face{font-family:Never;src:url(skip.woff2)}</style>
        <body><div>AA</div><script>
        const log=[],set=document.fonts;
        set.onloading=()=>log.push("start");
        set.onloadingdone=e=>log.push(e.fontfaces.map(f=>f.family).join("+"));
        (async()=>{
            await set.ready;
            const [first]=set;
            const pending=first.load();
            const cycle=set.ready;
            await pending;
            document.querySelector("div").style.fontFamily="Next";
            await cycle;
            document.title=[...log,set.status,...Array.from(set,f=>f.status)].join(" ");
        })();
        </script>"#
                .to_vec(),
        ),
        "/first.woff2" | "/next.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        title, "start First+Next loaded loaded loaded unloaded",
        "{requests:?}"
    );
    assert_eq!(requests, ["/index.html", "/first.woff2", "/next.woff2"]);
}

#[test]
fn webfont_ready_load_from_done_handler() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
        <title>pending</title>
        <style>@font-face{font-family:First;src:url(first.woff2)}
        @font-face{font-family:Second;src:url(second.woff2)}</style>
        <body><script>
        const log=[],set=document.fonts,[first,second]=set;
        let cycle;
        set.onloading=()=>log.push("start");
        set.onloadingdone=e=>{
            log.push(e.fontfaces[0].family);
            if(e.fontfaces[0]===first){
                second.load();
                log.push(set.ready===cycle,set.status);
            } else document.title=log.join(" ");
        };
        (async()=>{
            await set.ready;
            first.load();
            cycle=set.ready;
            await cycle;
            log.push("ready");
        })();
        </script>"#
                .to_vec(),
        ),
        "/first.woff2" | "/second.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        title, "start First true loading ready start Second",
        "{requests:?}"
    );
    assert_eq!(requests, ["/index.html", "/first.woff2", "/second.woff2"]);
}

#[test]
fn webfont_html_computed_style_requests() {
    let page = r#"<!doctype html>
<style>
@font-face{font-family:Score;src:url(used.woff2) format("woff2");unicode-range:U+0030-0039}
@font-face{font-family:Score;src:url(unused.woff2) format("woff2");unicode-range:U+0061-007a}
@font-face{font-family:Other;src:url(hidden.woff2) format("woff2")}
body{font:32px Score}aside{display:none;font-family:Other}
</style>
<title>pending</title><div>123</div><aside>abc</aside>
<script>
document.fonts.onloadingdone=()=>{
    document.title=Array.from(document.fonts,f=>f.status).join(",");
};
</script>"#;
    let (title, requests) = serve_raw("/index.html", move |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            page.as_bytes().to_vec(),
        ),
        "/used.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            fs::read("script/tests/woff2/Ahem-metrics.woff2").unwrap(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "loaded,unloaded,unloaded", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/used.woff2"]);
}

#[test]
fn webfont_linked_css_redirect_and_parser_order() {
    let (title, requests) = serve_raw("/page/index.html", |path, _, headers, _| {
        match path{
        "/page/index.html"=>("200 OK".into(),"text/html".into(),br#"<!doctype html>
        <title>pending</title>
        <style>@font-face{font-family:First;src:url(skip1.woff2) format(woff2)}</style>
        <link rel="StyleSheet" href="/start.css">
        <style>@font-face{font-family:Last;src:url(skip2.woff2) format(woff2)}</style>
        <script>
        const faces=Array.from(document.fonts);
        const names=faces.map(f=>f.family).join(',');
        document.title=names;
        document.fonts.onloadingdone=()=>{
          const ctx=new OffscreenCanvas(1,1).getContext("2d");
          ctx.font="32px Square";
          const width=ctx.measureText("AA").width;
          document.querySelector('link').remove();
          const rest=Array.from(document.fonts);
          document.title=[names,faces[1].status,width,rest.length,rest[0]===faces[0],rest[1]===faces[2]].join(' ');
        };
        </script>
        <body><div>AA</div>"#.to_vec()),
        "/start.css"=>{
            assert!(headers.iter().any(|h|h.eq_ignore_ascii_case("accept: text/css,*/*;q=0.1")),"{headers:?}");
            std::thread::sleep(std::time::Duration::from_millis(70));
            ("302 Found\r\nLocation: /static/css/site.css".into(),"text/plain".into(),vec![])
        }
        "/static/css/site.css"=>("200 OK".into(),"Text/CSS; charset=UTF-8".into(),br#"
            /* @font-face{font-family:Fake;src:url(skip.woff2)} */
            @font-face{font-family:Square;src:url("../fonts/square.woff2") format("woff2")}
            div{font:32px Square}
        "#.to_vec()),
        "/static/fonts/square.woff2"=>("200 OK".into(),"font/woff2".into(),include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec()),
        _=>panic!("unexpected request {path}"),
    }
    });
    assert_eq!(
        title, "First,Square,Last loaded 64 2 true true",
        "{requests:?}"
    );
    assert_eq!(
        requests,
        [
            "/page/index.html",
            "/start.css",
            "/static/css/site.css",
            "/static/fonts/square.woff2"
        ]
    );
}

#[test]
fn webfont_linked_css_origin_and_mime() {
    use std::net::TcpListener;
    let main = TcpListener::bind("127.0.0.1:0").unwrap();
    let start = main.local_addr().unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let external = other.local_addr().unwrap();
    let rule = b"@font-face{font-family:Hidden;src:url(secret.woff2) format(woff2)}";
    let (title, requests) = super::modules::serve_listeners(
        "/index.html",
        "127.0.0.1",
        vec![main, other],
        None,
        move |path, _, _, _| {
            match path{
            "/index.html"=>("200 OK".into(),"text/html".into(),format!(r#"<!doctype html>
              <link rel=stylesheet href="/wrong.css">
              <link rel=stylesheet href="/out.css">
              <link rel=stylesheet href="http://{external}/other.css">
              <style media="print">@font-face{{font-family:Print;src:url(print.woff2) format(woff2)}}</style>
              <script>document.title=String(document.fonts.size)</script>"#).into_bytes()),
            "/wrong.css"=>("200 OK".into(),"text/plain".into(),rule.to_vec()),
            "/out.css"=>(format!("302 Found\r\nLocation: http://{external}/middle.css"),"text/plain".into(),vec![]),
            "/middle.css"=>(format!("302 Found\r\nLocation: http://{start}/back.css"),"text/plain".into(),vec![]),
            "/back.css"|"/other.css"=>("200 OK".into(),"text/css".into(),rule.to_vec()),
            _=>panic!("unexpected request {path}"),
        }
        },
        |_, _| false,
    );
    assert_eq!(title, "0", "{requests:?}");
    assert!(requests.iter().any(|p| p == "/back.css"), "{requests:?}");
}

#[test]
fn webfont_linked_css_without_scripts() {
    let (_, requests) = serve_raw("/index.html", |path, _, _, _| match path {
        "/index.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
            <link rel="stylesheet" href="css/typography.css">
            <div>AA</div>"#
                .to_vec(),
        ),
        "/css/typography.css" => (
            "200 OK".into(),
            "text/css".into(),
            br#"
            @font-face{font-family:Square;src:url(used.woff2) format(woff2)}
            @font-face{font-family:Other;src:url(unused.woff2) format(woff2)}
            div{font:32px Square}
        "#
            .to_vec(),
        ),
        "/css/used.woff2" => (
            "200 OK".into(),
            "font/woff2".into(),
            include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
        ),
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(
        requests,
        ["/index.html", "/css/typography.css", "/css/used.woff2"]
    );
}

#[test]
fn webfont_import_chain_redirect_cycle_and_media() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| {
        let css = |text: &str| {
            (
                "200 OK".to_string(),
                "text/css".to_string(),
                text.as_bytes().to_vec(),
            )
        };
        match path {
            "/index.html" => (
                "200 OK".into(),
                "text/html".into(),
                br#"<!doctype html>
            <link rel=stylesheet href="/base.css">
            <script>
              const names=Array.from(document.fonts, f=>f.family).join(",");
              document.title=names;
              document.fonts.onloadingdone=()=>{
                const c=new OffscreenCanvas(1,1).getContext("2d");c.font="30px Square";
                document.title=names+" "+c.measureText("AA").width;
              };
            </script><div>AA</div>"#
                    .to_vec(),
            ),
            "/base.css" => (
                "302 Found\r\nLocation: /css/base.css".into(),
                "text/plain".into(),
                vec![],
            ),
            "/css/base.css" => css(r#"@import "theme/layout.css" screen;
            @font-face {font-family:Base;src:url(skip.woff2) format(woff2)}
            div {font:30px Square}"#),
            "/css/theme/layout.css" => css(r#"@import url(../fonts.css);
            @font-face {font-family:Layout;src:url(skip.woff2) format(woff2)}"#),
            "/css/fonts.css" => {
                std::thread::sleep(std::time::Duration::from_millis(80));
                css(r#"@import "base.css#again";
                @media print { @font-face {font-family:Print;src:url(skip.woff2) format(woff2)} }
                @media screen and (min-width:100px) {
                   @font-face {font-family:Square;src:url(../fonts/a.woff2) format(woff2)}
                }"#)
            }
            "/fonts/a.woff2" => (
                "200 OK".into(),
                "font/woff2".into(),
                include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec(),
            ),
            _ => panic!("unexpected request {path}"),
        }
    });
    assert_eq!(title, "Square,Layout,Base 60", "{requests:?}");
    assert_eq!(
        requests,
        [
            "/index.html",
            "/base.css",
            "/css/base.css",
            "/css/theme/layout.css",
            "/css/fonts.css",
            "/fonts/a.woff2"
        ]
    );
}

#[test]
fn webfont_import_inline_order_and_failure() {
    let (title, requests) = serve_raw("/page.html", |path, _, _, _| match path {
        "/page.html" => (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
            <style>
              @import "missing.css"; @import url(first.css) screen;
              @font-face{font-family:Second;src:url(two.woff2) format(woff2)}
            </style>
            <script>
              const a=Array.from(document.fonts);
              const names=a.map(f=>f.family).join(",");
              document.querySelector('style').remove();
              document.title=names+" "+document.fonts.size;
            </script>"#
                .to_vec(),
        ),
        "/missing.css" => ("404 Not Found".into(), "text/css".into(), vec![]),
        "/first.css" => {
            std::thread::sleep(std::time::Duration::from_millis(60));
            (
                "200 OK".into(),
                "text/css".into(),
                b"@font-face{font-family:First;src:url(one.woff2) format(woff2)}".to_vec(),
            )
        }
        _ => panic!("unexpected request {path}"),
    });
    assert_eq!(title, "First,Second 0", "{requests:?}");
    assert_eq!(requests.len(), 3);
}

#[test]
fn css_escape() {
    upstream("/css/cssom/escape.html", 10);
}

#[test]
fn webfont_supports_rules_and_imports() {
    let (title, requests) = serve_raw("/index.html", |path, _, _, _| {
        match path {
        "/index.html"=>("200 OK".into(),"text/html".into(),br#"<!doctype html>
        <style>
            @import "skipped.css" supports(display:not-real);
            @import "active.css" layer(test) supports(display:grid) screen;
            @supports (display:grid) and (not (unknown:1)) {
              @media screen {
                @font-face{font-family:Local;src:url(unused.woff2) format(woff2)}
              }
            }
            @supports (display:grid) or invalid {
              @font-face{font-family:Invalid;src:url(invalid.woff2)}
            }
        </style>
        <script>
            const before = Array.from(document.fonts);
            const tag=document.createElement("style");
            tag.textContent="@supports selector(.x) { @font-face{font-family:Added;src:url(unused.woff2)} }";
            document.head.appendChild(tag);
            const names=Array.from(document.fonts,f=>f.family).join(",");
            tag.remove();
            const unchanged=before.every((f,i)=>Array.from(document.fonts)[i]===f);
            document.title=names+" "+unchanged+" "+document.fonts.size;
        </script>"#.to_vec()),
        "/active.css"=>{
            std::thread::sleep(std::time::Duration::from_millis(70));
            ("200 OK".into(),"text/css".into(),br#"
                @supports font-format(woff2) {
                    @font-face{font-family:Imported;src:url(unused.woff2)}
                }
                @supports font-format(svg) {
                    @font-face{font-family:Skipped;src:url(unused.svg)}
                }
            "#.to_vec())
        }
        p=>panic!("unexpected request {p}")
    }
    });
    assert_eq!(title, "Imported,Local,Added true 2", "{requests:?}");
    assert_eq!(requests, ["/index.html", "/active.css"]);
}

#[test]
fn css_supports_api() {
    let (title, _) = serve_raw("/index.html", |_, _, _, _| {
        (
            "200 OK".into(),
            "text/html".into(),
            br#"<!doctype html>
    <script>
    let order="";
    const prop={toString(){order+="p";return "display"}};
    const val={toString(){order+="v";return "grid"}};
    let missing=false;
    try { CSS.supports() } catch(e) {missing=e instanceof TypeError}
    const answers=[
      missing, CSS.supports.length===1, String(CSS)==="[object CSS]",
      CSS.supports(prop,val), order==="pv",
      CSS.supports("font-format(WOFF2)"), CSS.supports("font-tech(features-opentype)"),
      CSS.supports("selector(article > .note)"), !CSS.supports("selector(a, b)"),
      CSS.supports("(display: grid) and (not (unknown: 1))"),
      CSS.supports("color: red !important"), !CSS.supports("color","red !important"),
      CSS.supports("--check","a b"), !CSS.supports("width","1em; height:2em"),
      !CSS.supports("display: grid","block"), !CSS.supports("font-format('woff2')"),
      !CSS.supports("not (display:grid) or (color:red)"),
      !CSS.supports("(display:grid) or (color:red) and (color:red)"),
      !CSS.supports("not (bad])"), CSS.supports("not unknown(1)"),
      CSS.supports("DISPLAY","grid"), !CSS.supports("color","invalid")
    ];
    document.title=answers.map((v,i)=>v?"":String(i)+",").join("")||"passed";
    </script>"#
                .to_vec(),
        )
    });
    assert_eq!(title, "passed");
}

#[test]
fn webfont_format_and_tech_import() {
    let (title, requests) = serve_raw("/start", |path, _, _, _| {
        match path {
        "/start"=>("200 OK".into(),"text/html".into(),br#"<!doctype html>
            <style>
              @import "never.css" supports(font-tech(features-graphite));
              @import "fonts.css" supports(font-format(woff2) and font-tech(features-opentype)) screen;
            </style>
            <title>waiting</title><script>
            (async()=>{
              const names=Array.from(document.fonts,f=>f.family);
              const [face]=await document.fonts.load("32px Square","AA");
              const c=new OffscreenCanvas(1,1).getContext("2d");
              c.font="32px Square";
              document.title=[names,face.status,c.measureText("AA").width,
                CSS.supports("font-tech(features-opentype) and font-format(woff2)"),
                CSS.supports("font-tech(features-graphite)")].join(" ");
            })()
            </script>"#.to_vec()),
        "/fonts.css"=>("200 OK".into(),"text/css".into(),br#"
            @import "skipped.css" supports(not font-format(woff2));
            @import "nested.css" layer(type) supports(font-tech(variations));
        "#.to_vec()),
        "/nested.css"=>{
            std::thread::sleep(std::time::Duration::from_millis(60));
            ("200 OK".into(),"text/css".into(),br#"
              @supports font-tech(features-opentype) {
                @font-face{font-family:Square;src:
                  url(no.woff2) tech(features-graphite),
                  url(empty.woff2) tech(),
                  url(quoted.woff2) tech("variations"),
                  url(invalid.woff2) tech(variations,),
                  url(bad.woff2) tech(variations, color-svg),
                  url(missing.woff2) tech(variations features-opentype),
                  url(reversed.woff2) tech(variations) format(woff2),
                  url(used.woff2) format(woff2) tech(features-opentype, Variations),
                  url(last.woff2)}
              }
            "#.to_vec())
        }
        "/used.woff2"=>("200 OK".into(),"font/woff2".into(),include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec()),
        p=>panic!("unexpected request {p}")
    }
    });
    assert_eq!(title, "Square loaded 64 true false", "{requests:?}");
    assert_eq!(
        requests,
        ["/start", "/fonts.css", "/nested.css", "/used.woff2"]
    );
}

#[test]
fn webfont_script_tech_hint() {
    let (title, requests) = serve_raw("/page", |path, _, _, _| {
        match path {
        "/page"=>("200 OK".into(),"text/html".into(),br#"<!doctype html>
        <title>waiting</title><script>
          const face=new FontFace("Example","url(/never) tech(color-svg), url(/ok) tech(features-opentype)");
          const bad=new FontFace("Invalid","url(/bad) tech(variations,)");
          Promise.all([face.load(),bad.loaded.catch(e=>e.name)]).then(([f,error])=>{
            document.title=[f.status,bad.status,error].join(" ");
          });
        </script>"#.to_vec()),
        "/ok"=>("200 OK".into(),"font/woff2".into(),include_bytes!("../../script/tests/woff2/Ahem-metrics.woff2").to_vec()),
        p=>panic!("unexpected request {p}")
    }
    });
    assert_eq!(title, "loaded error SyntaxError", "{requests:?}");
    assert_eq!(requests, ["/page", "/ok"]);
}

#[test]
fn css_animation_delay_pseudo_and_seek_reftests() {
    let render = |file: &str| {
        let path = std::path::Path::new(ROOT)
            .join("css-animation-reftests")
            .join(file);
        screenshot(&path, "css-animation-ref")
    };
    for (test, reference) in [
        (
            "animation-opacity-pause-and-set-time.html",
            "animation-opacity-pause-and-set-time-ref.html",
        ),
        (
            "animation-transform-pause-and-set-time.html",
            "animation-transform-pause-and-set-time-ref.html",
        ),
        ("animation-delay-008.html", "animation-common-ref.html"),
        ("animation-delay-009.html", "animation-common-ref.html"),
        ("animation-delay-010.html", "animation-common-ref.html"),
        ("animation-delay-011.html", "animation-common-ref.html"),
        (
            "animation-delay-012.html",
            "ref-filled-green-200px-square.html",
        ),
        (
            "animation-pseudo-dynamic-001.html",
            "animation-pseudo-dynamic-001-ref.html",
        ),
    ] {
        let expected = render(reference);
        let actual = render(test);
        assert!(
            expected
                .as_chunks::<4>()
                .0
                .iter()
                .any(|&[r, g, b, a]| g > r && g > b && a == 255),
            "{reference} has no green square"
        );
        assert!(expected == actual, "{test} and {reference} differ at 500ms");
    }
}

#[test]
fn css_animation_added_by_timer_starts_at_callback_time() {
    let path = std::env::temp_dir().join(format!("timed-animation-{}.html", std::process::id()));
    fs::write(&path,r#"<!doctype html><style>
body{margin:0}div{width:20px;height:20px;background:green}
@keyframes slide{from{margin-left:0}to{margin-left:200px}}
</style><div></div>
<script>setTimeout(()=>document.querySelector('div').style.animation='slide 1s linear',250)</script>"#).unwrap();
    let pixels = screenshot(&path, "timed-animation");
    fs::remove_file(&path).unwrap();
    let at = |x: usize| &pixels[(6400 + x) * 4..(6400 + x) * 4 + 4];
    assert_eq!(at(49), [255; 4]);
    assert_eq!(at(50), [0, 128, 0, 255]);
    assert_eq!(at(69), [0, 128, 0, 255]);
    assert_eq!(at(70), [255; 4]);
}

#[test]
fn animation_reverse_running_reftest() {
    let dir = std::path::Path::new(ROOT).join("animation-rate-reftest");
    let mut html = fs::read_to_string(dir.join("reverse-running-animation.html")).unwrap();
    for src in ["/common/reftest-wait.js", "../../testcommon.js"] {
        let js = fs::read_to_string(dir.join(src.rsplit('/').next().unwrap())).unwrap();
        html = html.replace(
            &format!(r#"<script src="{src}"></script>"#),
            &format!(
                "<script>{}</script>",
                js.replace("</script>", r"<\/script>")
            ),
        );
    }
    assert!(!html.contains("<script src="));
    let path = std::env::temp_dir().join(format!("reverse-running-{}.html", std::process::id()));
    fs::write(&path, html).unwrap();
    // Guard against a vacuous match if script never starts.
    let before = screenshot_at(&path, "before-reverse", 20);
    let after = screenshot_at(&path, "after-reverse", 200);
    fs::remove_file(path).unwrap();
    let expected = screenshot_at(
        &dir.join("reverse-running-animation-ref.html"),
        "reverse-ref",
        200,
    );
    let at = (12 * 640 + 12) * 4;
    assert_eq!(before[at..at + 4], [255, 0, 0, 255]);
    assert_eq!(after[at..at + 4], [0, 128, 0, 255]);
    assert!(
        after == expected,
        "reverse-running-animation differs from its reference"
    );
}
