use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
};
fn app() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_chromium-rust"));
    command
        .env("PATH", "")
        .env_remove("DISPLAY")
        .arg("--headless");
    command
}

#[test]
fn rejects_active_urls_and_the_old_launcher_flag() {
    for arg in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "--browser",
        "https://user:secret@example.org/",
    ] {
        assert!(!app().arg(arg).output().unwrap().status.success());
    }
}
#[test]
fn html_render_needs_no_display_or_executable_path() {
    let output = app()
        .args(["--file", "examples/sample.html", "--no-script"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("대기 중"));
    assert!(!text.contains("document.title"));
}
#[test]
fn resource_and_html_are_loaded_by_rust() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for (path, mime, body) in [
            (
                "/",
                "text/html",
                "<title>Rust</title><link rel='stylesheet' href='/app.css'><body>fixture</body>",
            ),
            ("/app.css", "text/css", "body {background: #123456}"),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut header = String::new();
            BufReader::new(&stream).read_line(&mut header).unwrap();
            assert!(header.starts_with(&format!("GET {path} ")));
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let png = std::env::temp_dir().join(format!("rust-html-{}.png", std::process::id()));
    let output = app()
        .arg(&url)
        .arg("--screenshot")
        .arg(&png)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("fixture"));
    let mut decoder = png::Decoder::new(BufReader::new(std::fs::File::open(&png).unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; decoder.output_buffer_size().unwrap()];
    decoder.next_frame(&mut buf).unwrap();
    assert_eq!(buf.last_chunk::<4>().unwrap(), &[18, 52, 86, 255]);
    std::fs::remove_file(png).unwrap();
    worker.join().unwrap();
}
