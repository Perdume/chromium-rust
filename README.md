# chromium-rust

설치된 Chromium을 Rust 명령줄 프로그램으로 실행합니다. 실행할 때마다 임시 프로필을 만들어 기존 브라우저의 로그인 정보와 방문 기록을 분리합니다. 같은 명령으로 연 탭은 이 프로필을 공유합니다.

## 실행

Rust 2024 에디션을 지원하는 안정판 Rust와 Chromium이 필요합니다. 일반 모드에서는 그래픽 세션이 필요합니다.

```sh
cargo run --locked -- https://www.rust-lang.org https://docs.rs
```

두 주소가 각각 별도 탭에서 열립니다. 주소에는 `http://` 또는 `https://`를 포함하세요. 공백이나 `&` 문자가 있는 주소는 셸에서 따옴표로 감싸세요.

기본 실행 파일은 `chromium`입니다. 다른 위치에 설치했다면 `--browser`로 지정합니다.

```sh
cargo run --locked -- --browser /usr/bin/chromium 'https://example.org/한글 경로?a=1&b=2'
```

화면이 없는 환경에서는 `--headless`로 주소 하나를 열 수 있습니다. 아래 예시는 로컬 서버가 3000번 포트에서 실행 중일 때 사용합니다.

```sh
cargo run --locked -- --headless http://127.0.0.1:3000/
```

페이지가 로드된 뒤에도 Chromium은 계속 실행됩니다. 창을 닫거나 터미널에서 **Ctrl+C**를 누르면 프로그램이 브라우저 종료를 기다린 뒤 임시 프로필을 삭제합니다. 강제 종료하면 임시 파일이 남을 수 있습니다. 종료 코드는 브라우저 프로세스의 결과를 나타내며, HTTP 응답 상태를 검사하지 않습니다.

## 개발 및 검증

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

테스트는 Chromium 설치 없이 실행할 수 있습니다. Unix에서는 대체 실행 파일로 탭별 인수 전달, 종료 코드, 임시 프로필 삭제를 검사합니다. Linux 릴리스 실행 파일은 `target/release/chromium-rust`입니다.
