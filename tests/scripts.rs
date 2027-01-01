// End-to-end tests must run the actual worker, including its process and IPC boundaries.
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

mod support;

fn binary() -> &'static PathBuf {
    static APP: OnceLock<PathBuf> = OnceLock::new();
    APP.get_or_init(|| {
        if let Some(exe) = std::env::var_os("CHROMIUM_RUST_TEST_BIN") {
            return std::fs::canonicalize(exe).unwrap();
        }
        let dest = PathBuf::from(env!("CARGO_BIN_EXE_chromium-rust"));
        // Parallel test invocations may still have the previous worker
        // running. Publish a complete executable by renaming a new inode.
        let tmp = dest.with_file_name(format!(".chromium-rust-js-{}", std::process::id()));
        std::fs::copy(support::worker(), &tmp).unwrap();
        std::fs::rename(tmp, dest.with_file_name("chromium-rust-js")).unwrap();
        dest
    })
}
fn run(no_script: bool) -> (String, Vec<String>) {
    let exe = binary();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/index.html", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let server = thread::spawn(move || {
        let mut tasks = Vec::new();
        while !stop.load(Ordering::SeqCst) {
            let Ok((mut conn, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            let recorded = recorded.clone();
            tasks.push(thread::spawn(move||{
                conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut reader=BufReader::new(&conn);
                let mut first=String::new();
                reader.read_line(&mut first).unwrap();
                let path=first.split_whitespace().nth(1).unwrap();
                for line in reader.lines(){
                    if line.unwrap().is_empty(){break}
                }
                recorded.lock().unwrap().push(path.to_owned());
                let (mime,body)=match path{
                    "/index.html"=>("text/html",r#"<!doctype html><meta charset=utf-8><base href="/js/">
                        <title>  HTML   문서  </title>
                        <body><p id="text">pending</p>
                        <script type="TEXT/JavaScript ">let log = document.readyState === 'loading' ? 'A' : 'X'; Promise.resolve().then(()=>log+='B');</script>
                        <script defer src="end.js"></script>
                        <script id="blocking" src="slow.js"></script><span id="after"></span>
                        <script language="javascript1.2">log+='D'</script>
                        <script nomodule>log+='X'</script>
                        <script type="application/json">log+='X'</script>
                        <script type="module" src="module.js"></script>
                        <script src="bad.js"></script>
                        <script src="redirect.js"></script>
                        <script src="masked.js" integrity="invalid"></script>
                        <script async src="async.js"></script>
                        <script>
                            log+='E';
                            document.addEventListener('DOMContentLoaded', e => {
                                if(e.target===document) document.title+='G';
                                Promise.resolve().then(()=>document.title+='H');
                            });
                            window.onload=()=>{ if(document.readyState==='complete') document.title+='I'; };
                        </script>"#),
                    "/js/slow.js"=>{thread::sleep(Duration::from_millis(120));("text/javascript","log+=document.currentScript.id==='blocking' && !document.querySelector('#after')?'C':'X'")},
                    "/js/end.js"=>("application/javascript","document.title=log+(document.readyState==='interactive'&&document.currentScript.src===new URL('/js/end.js',location.href).href&&document.currentScript.getAttribute('src')==='end.js'&&document.querySelector('#after')?'F':'X');document.getElementById('text').textContent=decodeURIComponent('%ED%95%9C%EA%B8%80')"),
                    "/js/module.js"=>("text/javascript","document.title+=document.currentScript===null&&document.readyState==='interactive'?'M':'X'"),
                    "/js/async.js"=>("text/javascript","document.getElementById('text').style.color='red';"),
                    "/js/bad.js"=>("text/plain","log+='bad'"),
                    "/js/final.js"=>("text/javascript","log+='R'"),
                    "/js/redirect.js"=>{
                        write!(conn,"HTTP/1.1 302 Found\r\nLocation: /js/final.js\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        return;
                    }
                    _=>("text/javascript","log+='unexpected'"),
                };
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }));
        }
        for task in tasks {
            task.join().unwrap()
        }
    });
    let mut cmd = Command::new(exe);
    cmd.env("PATH", "")
        .env_remove("DISPLAY")
        .args(["--headless", &url]);
    if no_script {
        cmd.arg("--no-script");
    }
    let result = cmd.output().unwrap();
    done.store(true, Ordering::SeqCst);
    server.join().unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(
        result.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut paths = requests.lock().unwrap().clone();
    paths.sort();
    (String::from_utf8(result.stdout).unwrap(), paths)
}
#[test]
fn worker_keeps_state_and_honors_script_order() {
    let (out, paths) = run(false);
    assert_eq!(
        paths,
        [
            "/index.html",
            "/js/async.js",
            "/js/bad.js",
            "/js/end.js",
            "/js/final.js",
            "/js/module.js",
            "/js/redirect.js",
            "/js/slow.js"
        ]
    );
    assert_eq!(out.trim(), "ABCDREFMGHI\n한글");
}
#[test]
fn disabled_scripts_skip_fetch() {
    let (out, paths) = run(true);
    assert_eq!(paths, ["/index.html"]);
    assert_eq!(out.trim(), "HTML 문서\npending");
}

#[path = "scripts/images.rs"]
mod images;

#[path = "scripts/bitmap.rs"]
mod bitmap;
#[path = "scripts/classic.rs"]
mod classic;
#[path = "scripts/clone.rs"]
mod clone;
#[path = "scripts/cors.rs"]
mod cors;
#[path = "scripts/dom.rs"]
mod dom;
#[path = "scripts/errors.rs"]
mod errors;
#[path = "scripts/events.rs"]
mod events;
#[path = "scripts/fetch.rs"]
mod fetch;
#[path = "scripts/file_api.rs"]
mod file_api;
#[path = "scripts/frames.rs"]
mod frames;
#[path = "scripts/module_cors.rs"]
mod module_cors;
#[path = "scripts/module_redirect.rs"]
mod module_redirect;
#[path = "scripts/modules.rs"]
mod modules;
#[path = "scripts/network_fetch.rs"]
mod network_fetch;
#[path = "scripts/paint.rs"]
mod paint;
#[path = "scripts/parser.rs"]
mod parser;
#[path = "scripts/rejections.rs"]
mod rejections;
#[path = "scripts/request.rs"]
mod request;
#[path = "scripts/streams.rs"]
mod streams;
#[path = "scripts/url.rs"]
mod url;
#[path = "scripts/wasm_memory.rs"]
mod wasm_memory;

#[test]
fn page_uses_v8_numeric_conversions() {
    let path =
        std::env::temp_dir().join(format!("chromium-rust-numbers-{}.html", std::process::id()));
    std::fs::write(
        &path,
        r#"<!doctype html><p id="result">pending</p>
    <script>
    const a=parseInt("111111111111",30);
    document.title=[a, Number.parseInt('1'.repeat(37),3), parseInt===Number.parseInt].join(' ');
    window.onload=()=>{
        const tiny = Number.parseFloat('2.4703282292062328e-324x');
        document.getElementById('result').textContent =
             [tiny === Number.MIN_VALUE, Object.is(parseFloat('-0'),-0),
              parseInt('0x12',4294967312), parseFloat('1.25e+')].join(' ');
    };
    </script>"#,
    )
    .unwrap();
    let out = Command::new(binary())
        .args(["--headless", "--file"])
        .arg(&path)
        .env("PATH", "")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.trim(),
        "18325551724137932 225141952945498700 true\ntrue true 18 1.25",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn virtual_timer_budget_applies_to_the_actual_frame() {
    use std::fs;
    let path = std::env::temp_dir().join(format!("rust-timers-{}.html", std::process::id()));
    let image = path.with_extension("png");
    fs::write(
        &path,
        r#"<!doctype html><title>start</title>
        <style>body{margin:0}div{background:red;width:100px;height:100px}</style>
        <div id="tile"></div><p id="state">pending</p>
        <script>
        window.addEventListener("load", () => {
            setTimeout(() => document.title = 'zero');
            const timer = setInterval(() => {
                document.title += '/' + performance.now();
                if (performance.now() === 20) {
                    clearTimeout(timer);
                    queueMicrotask(() => {
                        document.getElementById("tile").style.backgroundColor = "blue";
                        document.getElementById("state").textContent = "done";
                    });
                }
            }, 10);
        });
        </script>"#,
    )
    .unwrap();
    for (args, expected, rgb) in [
        (&[][..], "zero\npending", [255, 0, 0]),
        (
            &["--virtual-time-budget=19"],
            "zero/10\npending",
            [255, 0, 0],
        ),
        (
            &["--virtual-time-budget=20"],
            "zero/10/20\ndone",
            [0, 0, 255],
        ),
        (
            &["--virtual-time-budget=60000"],
            "zero/10/20\ndone",
            [0, 0, 255],
        ),
        (
            &["--virtual-time-budget=20", "--no-script"],
            "start\npending",
            [255, 0, 0],
        ),
    ] {
        let out = Command::new(binary())
            .args(args)
            .arg("--file")
            .arg(&path)
            .args(["--width=320", "--height=240", "--screenshot"])
            .arg(&image)
            .env("PATH", "")
            .env_remove("DISPLAY")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            expected,
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&image).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels[..3], rgb, "{args:?}");
    }
    fs::remove_file(path).unwrap();
    fs::remove_file(image).unwrap();
}

#[test]
fn page_formats_numbers_after_implicit_conversion() {
    let path =
        std::env::temp_dir().join(format!("chromium-rust-format-{}.html", std::process::id()));
    std::fs::write(
        &path,
        r#"<!doctype html><p id="result">pending</p><script>
        const x = +'0x1000000000000081';
        document.title = [x.toString(16), (1.25).toFixed(1),(-0.004).toFixed(2)].join(' ');
        window.onload = () => {
            document.getElementById('result').textContent =
                [Number.MIN_VALUE.toExponential(), (9.99).toPrecision(1),
                 (1e21).toFixed(2), (1e-6).toPrecision(), 1 / Number('-0')].join(' ');
        };
        </script>"#,
    )
    .unwrap();
    let out = Command::new(binary())
        .args(["--headless", "--file"])
        .arg(&path)
        .env("PATH", "")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "1000000000000100 1.3 -0.00\n5e-324 1e+1 1e+21 0.000001 -Infinity",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
