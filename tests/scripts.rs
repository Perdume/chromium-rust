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

fn binary() -> &'static PathBuf {
    static APP: OnceLock<PathBuf> = OnceLock::new();
    APP.get_or_init(|| {
        if let Some(exe) = std::env::var_os("CHROMIUM_RUST_TEST_BIN") {
            return std::fs::canonicalize(exe).unwrap();
        }
        // The two packages have independent ICU4X dependency graphs.
        let result = Command::new(env!("CARGO"))
            .args([
                "build",
                "--locked",
                "--manifest-path",
                "script/Cargo.toml",
                "--target-dir",
                "script/target",
            ])
            .status()
            .unwrap();
        assert!(result.success());
        let dest = PathBuf::from(env!("CARGO_BIN_EXE_chromium-rust"));
        std::fs::copy(
            "script/target/debug/chromium-rust-js",
            dest.with_file_name("chromium-rust-js"),
        )
        .unwrap();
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
                        <script src="slow.js"></script>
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
                    "/js/slow.js"=>{thread::sleep(Duration::from_millis(120));("text/javascript","log+='C'")},
                    "/js/end.js"=>("application/javascript","document.title=log+(document.readyState==='interactive'?'F':'X');document.getElementById('text').textContent=decodeURIComponent('%ED%95%9C%EA%B8%80')"),
                    "/js/async.js"=>("text/javascript","document.getElementById('text').style.color='red';"),
                    "/js/bad.js"=>("text/plain","log+='bad'"),
                    "/js/redirect.js"=>{
                        write!(conn,"HTTP/1.1 302 Found\r\nLocation: /unexpected.js\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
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
            "/js/redirect.js",
            "/js/slow.js"
        ]
    );
    assert_eq!(out.trim(), "ABCDEFGHI\n한글");
}
#[test]
fn disabled_scripts_skip_fetch() {
    let (out, paths) = run(true);
    assert_eq!(paths, ["/index.html"]);
    assert_eq!(out.trim(), "HTML 문서\npending");
}

#[path = "scripts/images.rs"]
mod images;

#[path = "scripts/paint.rs"]
mod paint;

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
