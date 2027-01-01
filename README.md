# Chromium Rust

Linux 데스크톱에서 Chromium을 독립 프로필로 실행합니다. Rust가 프로필, 실행 수명, 세션 복원 요청과 로컬 시작 화면을 관리합니다. 창, 탭, 주소창, 개발자 도구와 웹 렌더링은 **설치된 Chromium**이 담당합니다. Chromium 엔진 자체는 이 패키지에 포함되지 않습니다.

## 시작하기

그래픽 세션과 최신 Chromium이 필요합니다. Linux x86-64 배포판을 받았다면 압축을 풀고 해당 디렉터리에서 실행하세요.

```sh
./chromium-rust
```

소스에서 빌드하는 경우 안정판 Rust 1.101.0에서 확인한 명령입니다.

```sh
cargo build --release --locked
./target/release/chromium-rust
```

두 경우 모두 `./install.sh`로 현재 사용자의 앱 메뉴에 등록할 수 있습니다. 설치 경로는 `~/.local/bin/chromium-rust`이며 기본 브라우저 설정은 그대로 유지합니다. `chromium`이 PATH에 없다면 실행할 때 `--browser /path/to/chromium`을 지정하세요.

## 창과 탭

처음 실행하면 산과 호수가 그려진 시작 화면이 열립니다. 검색창 오른쪽의 아이콘을 눌러 Google, 네이버, YouTube 중 한 곳을 선택하세요. 이 설정은 시작 화면에만 적용됩니다. 주소창의 기본 검색 엔진은 Chromium 설정을 따릅니다.

- 바로가기 위에 마우스를 올리고 점 세 개를 누르면 수정하거나 삭제할 수 있습니다. 삭제 직후에는 실행취소가 가능합니다. 최대 10개를 저장할 수 있습니다.
- 오른쪽 아래 **Chromium 맞춤설정**에서 시작 화면의 배경과 바로가기 표시 여부를 바꿀 수 있습니다.
- 주소와 검색어는 입력 후 실행할 때만 해당 사이트로 전달됩니다. 시작 화면은 외부 아이콘이나 배경을 요청하지 않습니다.

| 동작 | 키 |
| --- | --- |
| 시작 화면으로 이동 | Alt+Home |
| 주소창 선택 | Ctrl+L |
| 뒤로, 앞으로 | Alt+←, Alt+→ |
| 새로고침 | Ctrl+R |
| 새 탭, 새 창 | Ctrl+T, Ctrl+N |
| 탭 닫기, 닫은 탭 복원 | Ctrl+W, Ctrl+Shift+T |
| 다음 탭, 이전 탭 | Ctrl+Tab, Ctrl+Shift+Tab |
| 페이지에서 찾기 | Ctrl+F |
| 다운로드, 방문 기록 | Ctrl+J, Ctrl+H |
| 북마크 추가 | Ctrl+D |

관리형 브라우저에서는 새 탭, 홈, 확장 프로그램, 북마크, 다운로드 등이 조직 정책을 따릅니다. Ctrl+T는 Chromium의 기본 새 탭을 엽니다. 프로그램은 새 프로필을 만들 때만 홈 버튼과 홈페이지를 설정합니다.

## 프로필과 세션

| 실행 인수 | 동작 |
| --- | --- |
| 없음 | 기본 프로필에서 시작하고 이전 세션이 있으면 Chromium에 복원 요청 |
| `--home` | 로컬 시작 화면 열기 |
| `--profile 개발` | 별도의 저장 프로필로 실행 |
| `--profile 개발 --new-window https://docs.rs` | 해당 프로필의 새 창에 주소 열기 |
| `--temporary` | 임시 프로필에서 시작 화면 열기 |
| `https://example.org https://docs.rs` | 기존 CLI 방식으로 임시 프로필에 두 탭 열기 |
| `--headless http://127.0.0.1:3000/` | 임시 프로필에서 웹 주소 하나를 창 없이 열기 |

일반 창은 마지막 창을 닫을 때까지, 헤드리스 모드는 페이지가 닫히거나 Ctrl+C를 누를 때까지 실행됩니다. 종료 코드는 Chromium 프로세스의 결과입니다. 프로세스를 강제 종료하면 임시 파일이 남을 수 있습니다. 이전 탭을 복원하려면 탭을 개별적으로 닫지 말고 창을 닫으세요.

프로필은 `$XDG_DATA_HOME/chromium-rust/profiles/<이름>`에 보관합니다. 기본 위치는 `~/.local/share/chromium-rust/profiles/`입니다. 이 디렉터리에는 쿠키와 방문 기록 등 개인 데이터가 포함될 수 있습니다.

시작 화면은 프로필마다 운영체제가 지정한 루프백 포트에서 실행됩니다. Rust 서버는 내장한 정적 리소스에 대한 GET과 HEAD만 처리합니다. 설정과 바로가기는 해당 브라우저의 로컬 저장소에 저장됩니다. 포트를 다른 프로세스가 사용 중이면 기존 시작 화면의 주소를 보호하기 위해 실행을 중단합니다. 이때는 다른 프로필로 열거나 포트가 비워진 뒤 다시 실행하세요.

## 검증

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Python Playwright와 Chromium이 설치되어 있으면 다음 명령으로 시작 화면도 검증할 수 있습니다. 테스트는 임시 브라우저에서 검색 요청을 가로채므로 외부로 검색어를 보내지 않습니다.

```sh
cargo run --locked -- --temporary --browser ./tests/start_page.py
```
