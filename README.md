# Chromium Rust 0.87.0

Linux용 실험적 웹 브라우저입니다. 설치된 Chromium, Blink, V8, WebView를 사용하지 않습니다. 기존 Rust 라이브러리 위에 창, 탭, 탐색, 네트워크, 렌더링과 DOM 연동을 구현했습니다. Chromium의 C++ 소스 전체를 Rust로 이식하거나 Chromium과의 호환성을 검증한 프로젝트는 아닙니다.

**신뢰할 수 있는 테스트 문서와 사이트에만 사용하세요.** 브라우저 수준의 샌드박스, 사이트 격리, 권한 관리가 완성되지 않았습니다. 로그인이나 결제에 사용하지 마세요. 스크립트 실행을 꺼도 외부 스타일과 이미지 요청은 발생할 수 있습니다.

0.4.0부터 Chromium 156.0.8078.159의 Blink, V8, Skia 원본에서 일부 함수를 Rust로 옮겨 실제 실행 경로에 연결했습니다. [소스 대응표 및 비교 방법](upstream/README.md)에서 이식한 범위와 검증 방법을 확인할 수 있습니다.

0.5.0에서는 Blink의 반응형 이미지 선택과 크기 계산 일부를 옮겼습니다. 창 크기와 페이지 확대율이 바뀌면 `<picture>`의 `<source>`, `srcset`, `sizes`를 다시 평가합니다. `examples/responsive.html`은 네트워크 연결 없이 CSS 너비 600픽셀을 기준으로 서로 다른 SVG를 보여 줍니다.

0.6.0에서는 Blink의 둥근 모서리, 종횡비, 이미지 배치 계산을 그리기 단계에 연결했습니다. PNG와 SVG에 `border-radius`를 적용하고 테두리와 안쪽 여백을 제외한 영역에 이미지를 그립니다. `object-fit`의 다섯 가지 값과 `object-position`을 처리할 때 페이지 배율과 이미지 후보의 픽셀 밀도를 반영합니다.

0.7.0에서는 V8의 정수 파서와 십진수 변환 코드를 Rust로 옮겨 `parseInt`와 `parseFloat`에 연결했습니다. `Number.parseInt`와 `Number.parseFloat`도 각각 같은 함수를 사용합니다. `examples/numbers.html`에서 큰 정수와 작은 소수, 음의 0을 처리하는 예제를 볼 수 있습니다.

0.8.0에서는 Blink 타이머의 등록, 취소, 중첩과 반복 처리를 Rust로 옮겼습니다. 창에서는 문서마다 타이머가 동작하고 페이지 이동이나 탭 닫기 때 해당 문서의 예약이 사라집니다. `examples/timers.html`은 250ms마다 카운터를 갱신한 뒤 마이크로태스크를 실행합니다.

0.9.0에서는 Blink의 애니메이션 프레임 콜백과 시간 정밀도 보정 코드를 옮겼습니다. `examples/frames.html`은 `requestAnimationFrame`으로 2초 동안 서로 다른 속도로 움직이는 막대 세 개를 그립니다. 탭을 전환하면 비활성 탭의 프레임 요청을 보류하고 다시 선택하면 실행합니다.

0.10.0에서는 Blink의 미디어 쿼리 판정과 변경 알림을 이식했습니다. `matchMedia`와 반응형 이미지의 조건을 공용 Rust 모듈에서 계산합니다. `examples/responsive.html`에서 창 너비를 바꾸면 CSS가 배경색을 바꾸고, `<picture>`가 풍경을 고르고, JavaScript가 풍경 이름과 화면 정보를 갱신합니다.

0.11.0에서는 V8의 숫자 출력과 문자열 입력 처리를 Rust로 옮겼습니다. `Number.prototype`의 `toString`, `toFixed`, `toExponential`, `toPrecision`을 지원합니다. `Number("0x1000000000000081")` 같은 긴 16진수 입력의 반올림도 수정했습니다. `examples/format.html`에서 같은 숫자를 네 가지 방법으로 볼 수 있습니다.

0.12.0에서는 Blink의 이벤트 리스너 등록과 이벤트 전달 코드를 이식했습니다. `examples/events.html`에서 버튼을 누르면 캡처, 대상, 버블링 순서를 볼 수 있습니다. 버블링 중단을 누르면 버튼에서 `stopPropagation()`을 호출합니다.

0.13.0에서는 JavaScript로 만든 요소와 텍스트를 실제 페이지에 추가하고, 옮기거나 지울 수 있습니다. [오늘의 책장](examples/dom.html)에서 책을 누르면 두 목록 사이를 오갑니다. 처음으로 버튼은 같은 요소를 원래 순서로 돌려놓습니다. 요소를 옮겨도 클릭 리스너는 유지됩니다.

0.14.0에서는 DOM 변경을 관찰하고 문장의 일부를 편집할 수 있습니다. [문장 편집실](examples/mutations.html)은 `Range`로 단어를 감싸고 `MutationObserver`로 변경 내용을 기록합니다. 다음 단어와 강조색 변경 버튼을 누르면 화면과 기록이 함께 바뀝니다.

0.15.0에서는 HTML 파서가 동기 스크립트에서 멈추고 실행이 끝나면 이어서 읽습니다. [스크립트 실행 순서](examples/parser.html)는 본문이 생기기 전부터 페이지 로드가 끝날 때까지 여섯 시점에 관찰한 결과를 보여 줍니다. 버튼으로 문서 상태와 실행 중인 스크립트 ID를 번갈아 볼 수 있습니다.

0.16.0에서는 같은 출처의 외부 JavaScript와 JSON 모듈을 불러옵니다. [글자색 고르기](examples/modules/index.html)는 JSON에서 색을 읽고 별도 JavaScript 파일의 함수로 명암 대비율을 계산합니다. 버튼을 누르면 선택한 색과 흰색 글자가 WCAG AA의 일반 텍스트 기준을 충족하는지 표시합니다.

0.17.0에서는 순환 참조가 있는 모듈의 구문 오류를 진입점마다 다시 선택합니다. 이름을 가져오지 못했을 때 오류 메시지에 요청한 경로와 이름을 표시합니다. 여러 경로에서 같은 변수를 내보내는 경우와 서로 다른 변수를 같은 이름으로 내보내는 경우를 구분합니다.

0.18.0에서는 인라인 `<script type="importmap">`으로 모듈 이름과 URL을 연결합니다. [글자색 고르기](examples/modules/index.html)는 `palette`와 `contrast`라는 이름으로 JSON과 JavaScript를 가져옵니다. 두 파일의 SHA-384 해시를 확인한 다음 색상 버튼을 만듭니다. 예제 파일을 수정할 때는 HTML의 `integrity` 값도 갱신해야 합니다.

0.19.0에서는 `URL.searchParams`와 주소의 쿼리가 양방향으로 갱신됩니다. [주말 산책 지도](examples/query.html)에서 공원이나 책방을 누르면 같은 이름의 `via` 항목을 추가하거나 선택한 장소만 지웁니다. 처음으로 버튼은 주소의 쿼리를 바꾸고 기존 목록으로 화면을 다시 그립니다. 인터넷 연결 없이 실행할 수 있습니다.

0.20.0에서는 메모리에서 파일을 만들고 비동기로 읽을 수 있습니다. [글자와 바이트](examples/bytes.html)에서 단어를 고르면 `File`을 만들고 `MessageChannel`로 전달합니다. `FileReader`가 읽은 글자를 `TextEncoder`로 인코딩해 각 글자의 UTF-8 바이트를 16진수로 표시합니다. 예제는 디스크에 파일을 쓰지 않습니다.

0.21.0에서는 `Blob.stream()`으로 바이트를 나눠 읽고 `textStream()`으로 UTF-8 텍스트를 읽을 수 있습니다. [한글을 나눠 읽기](examples/streams.html)에서 버퍼 크기를 2, 3, 4바이트로 바꾸면 ‘봄바람’을 읽는 도중 각 글자가 완성되는 시점을 확인할 수 있습니다.

0.22.0에서는 `WritableStream`으로 데이터를 순서대로 쓸 수 있습니다. 비동기 쓰기가 밀리면 `writer.ready`로 대기하고 `writer.abort()`로 중단 신호를 전달할 수 있습니다.

0.22.1에서는 JavaScript 콜백이 중첩 함수에서 던진 예외를 처리한 뒤 바깥 호출의 인수를 보존하도록 Boa의 Rust 실행기를 수정했습니다.

0.23.0에서는 `pipeThrough()`와 `pipeTo()`로 스트림을 연결합니다. [시간별 강수량](examples/pipeline.html)은 메모리의 CSV 파일을 읽고 `TransformStream`에서 기준에 맞는 행을 고릅니다. `WritableStream`이 막대그래프와 합계를 갱신합니다. 필터를 바꾸면 `AbortController`로 이전 작업을 취소합니다.

0.24.0에서는 `TextEncoderStream`과 `TextDecoderStream`을 지원합니다. 강수량 예제는 `file.stream().pipeThrough(new TextDecoderStream())`으로 바이트를 문자열로 바꿉니다. 한글이나 이모지가 두 입력에 나뉘어 들어오면 다음 입력을 기다려 한 글자로 복원합니다.

0.25.0에서는 [메모리가 커지면](examples/memory.html) 예제처럼 `WebAssembly.Memory`로 64 KiB 단위의 메모리를 만들고 `grow()`로 확장할 수 있습니다. 일반 고정 버퍼는 확장 시 이전 버퍼가 분리됩니다. 공유 고정 버퍼는 이전에 만든 뷰에서도 그 범위 안의 변경을 계속 볼 수 있습니다. 메모리 하나의 상한은 64 MiB이며 WebAssembly 모듈의 컴파일과 실행은 아직 지원하지 않습니다.

0.26.0에서는 `toResizableBuffer()`와 `toFixedLengthBuffer()`로 메모리의 버퍼 형식을 전환합니다. `maximum`을 지정한 메모리를 가변 버퍼로 전환하면 일반 버퍼는 `resize()`로, 공유 버퍼는 `grow()`로 크기를 늘릴 수 있습니다. [메모리 예제](examples/memory.html)에서 네 가지 형식으로 페이지를 추가하고 처음 만든 버퍼의 크기와 첫 바이트 값을 비교할 수 있습니다.

0.27.0에서는 `structuredClone()`과 `MessagePort.postMessage()`로 `Map`, `Set`, 정규식과 오류 객체도 복사할 수 있습니다. 같은 객체를 여러 번 참조하거나 자기 자신을 가리키는 구조도 보존합니다. 가변 버퍼와 뷰를 함께 복사하면 길이를 자동으로 추적하던 뷰는 복사본의 크기가 바뀌어도 그 길이를 따라갑니다.

0.28.0에서는 스크립트에서 `Headers`로 HTTP 헤더를 만들고 읽거나 수정할 수 있습니다. 이름의 대소문자를 구분하지 않고, 중복 헤더를 합칩니다. `Set-Cookie`는 순회할 때와 `getSetCookie()`로 읽을 때 개별 값이 유지됩니다.

0.29.0에서는 [색으로 읽는 응답](examples/response.html) 예제에서처럼 `Response.json()`으로 만든 응답을 복제해 JSON과 바이트로 각각 읽을 수 있습니다. `Response` 생성자에 문자열, 바이트 버퍼나 뷰, Blob, File, URLSearchParams, FormData, ReadableStream을 전달할 수 있습니다. 응답의 본문을 읽거나 취소하면 `bodyUsed`가 바뀝니다.

0.30.0에서는 `Request`로 요청을 만들고 `clone()`으로 본문을 두 번 읽을 수 있습니다. 요청을 복제하면 헤더는 따로 수정할 수 있고 원래 요청의 취소 신호는 복제본에도 전달됩니다. `new Request(기존요청)`이 성공하면 기존 요청의 본문은 사용한 상태로 바뀝니다. `no-cors` 모드에서는 허용된 메서드와 헤더만 사용할 수 있습니다.

0.31.0에서는 `fetch()`로 같은 출처의 HTTP(S) 주소와 `data:` URL을 읽을 수 있습니다. 예를 들어 로컬 파일에서도 다음 스크립트를 실행하면 문서 제목이 `42`로 바뀝니다.

```html
<script>
  fetch("data:application/json,%7B%22answer%22%3A42%7D")
    .then(response => response.json())
    .then(data => { document.title = String(data.answer) })
</script>
```

0.32.0에서는 `fetch()`로 문자열, URLSearchParams, FormData, Blob, File, ArrayBuffer 및 배열 뷰를 같은 출처의 HTTP(S) 서버에 전송할 수 있습니다. GET과 HEAD는 본문을 허용하지 않습니다. POST가 301이나 302 응답을 받으면 GET으로 바뀝니다. 303에서는 HEAD를 제외한 메서드가 GET으로 바뀝니다. 메서드가 바뀌면 본문과 관련 헤더를 제거하며 307과 308에서는 본문을 보존합니다. `window.location`과 `document.location`에서 현재 문서의 주소와 출처를 읽을 수 있습니다. 주소를 대입해 이동하는 기능은 미구현입니다.

한 문서에서 `fetch()`로 HTTP 요청을 128회까지 시작할 수 있습니다. 각 요청은 허용된 리디렉션을 20회까지 따라갑니다. 요청과 응답의 본문은 각각 최대 4,000,000바이트입니다. 한 번에 전달하는 요청 묶음은 Base64 인코딩과 메타데이터를 포함해 5,500,000바이트까지 허용합니다. `keepalive`가 지정된 대기 요청의 본문 합계는 64 KiB까지입니다. 페이지를 닫은 뒤 전송이 계속되는 동작은 지원하지 않습니다.

0.33.0에서는 일반 HTTP(S) 응답 헤더가 도착하면 `fetch()`가 `Response`를 반환합니다. 서버가 보내는 중에도 `response.body.getReader()`로 바이트를 읽을 수 있습니다. 전송 중 연결이 끊겨 본문이 불완전하면 읽기 작업과 `reader.closed`가 실패합니다. `integrity`로 해시를 지정한 경우에는 전체 응답을 검증한 뒤 공개합니다.

`AbortSignal`로 본문 수신을 중단하면 대기 중인 읽기 작업에 취소 사유를 전달합니다. 처리 중인 소켓 읽기는 데이터가 도착하거나 제한 시간이 지날 때까지 계속될 수 있습니다. 수신한 바이트는 읽을 때까지 메모리에 남습니다. `fetch()`에서 쿠키 전송과 저장, ReadableStream 업로드, HTTP 캐시는 지원하지 않습니다. 임의의 사이트를 탐색하기에는 보안 기능이 부족합니다.

0.34.0에서는 `fetch()`의 CORS 모드에서 같은 호스트의 다른 포트와 루프백 주소 간 요청을 지원합니다. 예를 들어 `http://localhost:8000`에서 `http://localhost:9000/data`를 읽으려면 대상 서버가 해당 출처를 허용해야 합니다. 메서드나 헤더에 따라 먼저 OPTIONS를 전송합니다. 사전 요청이 실패하면 본문을 보내지 않습니다. 일반 GET 요청 등은 서버에 도달할 수 있으며, 응답을 읽기 전에 출처를 검사합니다.

`credentials: "include"`이면 서버가 정확한 출처를 지정하고 `Access-Control-Allow-Credentials: true`를 반환해야 합니다. 이 옵션으로도 브라우저의 쿠키 저장소는 공유하지 않습니다. 임의의 외부 호스트 요청은 차단합니다.

0.35.0부터 브라우저가 성공한 CORS 사전 요청의 허용 조건을 메모리에 저장합니다. 문서 출처와 대상 URL이 같고 허용된 메서드·헤더와 인증 조건이 맞으면 OPTIONS를 생략합니다. 유효 기간은 기본 5초이며 서버가 지정해도 최대 2시간입니다. 실제 응답의 출처 허용 여부는 매번 검사합니다.

`fetch()`에서 `cache: "no-store"`를 쓰면 사전 요청 캐시를 읽거나 갱신하지 않습니다. `reload`와 `no-cache`는 OPTIONS를 다시 보내고 성공한 결과를 저장합니다. 페이지와 응답 본문을 저장하는 HTTP 캐시는 아직 없습니다.

0.36.0에서는 같은 호스트의 다른 포트 또는 루프백 주소 간에 HTTP 문서에서 HTTPS 서버로 요청을 보낼 수 있습니다. HTTPS에서 HTTP로 내려가는 요청은 차단합니다. 인증서 검증은 `mode: "no-cors"`에서도 적용합니다.

다른 출처에 `no-cors`로 요청하면 서버가 응답해도 스크립트에는 `type`이 `opaque`이고 상태 코드가 0인 응답을 돌려줍니다. 주소와 헤더는 비어 있고 본문은 `null`입니다. 같은 출처에서 끝나는 일반 요청은 내용을 읽을 수 있습니다. 다른 출처를 거쳐 돌아온 경우에는 응답 내용을 계속 숨깁니다. 서버가 `Cross-Origin-Resource-Policy`로 접근을 제한한 경우에는 리디렉션을 포함해 각 단계에서 허용 여부를 검사합니다.

0.37.0부터 `fetch()`의 CORS 모드에서도 허용된 호스트 간 리디렉션을 따라갑니다. 출처가 바뀌면 `Authorization`을 제거하고 새 목적지에 필요한 사전 요청을 보냅니다. 사전 요청 자체가 리디렉션되면 실패합니다. `same-origin` 모드에서는 출처가 바뀌는 리디렉션을 차단합니다.

예를 들어 문서 A가 다른 출처 B에 보낸 요청을 B가 C로 넘기면 C에는 `Origin: null`이 전달됩니다. 이때 사전 요청 캐시를 읽거나 갱신하지 않습니다. C가 원래 출처 A여도 CORS 검사를 거쳐야 합니다. B가 같은 출처 안에서 경로만 바꾸면 기존 출처 값을 유지합니다.

0.38.0부터 `fetch()`의 HTTP 요청과 CORS 사전 요청에 `Referer`를 설정합니다. 기본값은 `strict-origin-when-cross-origin`입니다. 같은 출처에는 문서 경로와 쿼리를 포함하고 다른 출처에는 출처만 보냅니다. 사용자 이름, 비밀번호와 URL 조각은 제거합니다. 리디렉션을 따라갈 때 이미 제거한 정보는 복원하지 않습니다.

문서 응답의 `Referrer-Policy`와 HTML 파서가 읽은 `<meta name="referrer">`를 적용합니다. 개별 호출에서 `referrerPolicy`와 `referrer`를 지정할 수 있습니다. 예를 들어 `fetch("/data", {referrer: ""})`는 이 헤더를 보내지 않습니다. 스크립트가 동적으로 바꾼 meta 요소, 페이지 이동과 이미지 로더에는 아직 이 동작을 연결하지 않았습니다.

0.39.0부터 JavaScript와 JSON 모듈을 다른 출처에서도 가져올 수 있습니다. 예를 들어 `http://localhost:8000` 문서에서 `http://localhost:8001/app.js`를 가져올 때 서버가 문서 출처를 CORS로 허용해야 합니다. 이 검사는 모듈의 정적·동적 import에도 적용합니다. 허용 범위는 같은 호스트의 다른 포트, HTTP에서 HTTPS로의 전환, 루프백 주소 사이의 요청입니다.

`<script type="module" crossorigin="use-credentials">`는 정확한 문서 출처와 `Access-Control-Allow-Credentials: true`를 요구합니다. 교차 출처 모듈에 쿠키는 아직 보내지 않습니다. 하위 모듈 요청의 `Referer`는 상위 모듈 URL과 정책에 따라 결정됩니다. 상위 응답에서 유효한 `Referrer-Policy`를 받으면 이후 하위 요청에 적용합니다.

0.40.0부터 JavaScript와 JSON 모듈 요청에서 HTTP 리디렉션을 최대 20회 따라갑니다. 각 단계에서 목적지와 응답의 CORS 허용 여부를 검사합니다. 최종 응답이 MIME 유형과 무결성 검사를 통과해야 모듈을 실행합니다.

예를 들어 `/start.js`가 `/v2/app.js`로 연결되면 그 안의 `import "./data.js"`는 `/v2/data.js`를 가져옵니다. `import.meta.url`과 `import.meta.resolve()`도 최종 주소를 사용합니다. 같은 문서에서 `/start.js`를 다시 가져오면 기존 모듈을 재사용합니다. `/v2/app.js`를 직접 가져오면 별개의 모듈로 처리합니다.

0.41.0부터 HTML 파서와 JavaScript가 추가한 일반 `<script src>`에도 위의 호스트 범위와 리디렉션 한도를 적용합니다. `crossorigin`이 있으면 CORS를 검사합니다. 속성이 없으면 교차 출처에서 받은 파일은 JavaScript MIME 유형을 명시해야 합니다. 이때 서버의 `Cross-Origin-Resource-Policy`를 검사하고, 스크립트 실행 중 발생한 예외는 페이지에 `Script error.`로 알립니다. 다른 출처를 거쳐 같은 출처로 돌아와도 예외 내용은 숨깁니다.

예외 정보를 공개할 수 있는 외부 일반 스크립트에서 `import("./data.js")`를 호출하면 최종 응답 주소를 기준으로 경로를 계산합니다. 타이머 안에서 호출해도 같은 규칙이 적용됩니다. 오류를 숨기는 스크립트는 기준 주소가 `about:blank`여서 이 상대 경로를 사용할 수 없습니다. 교차 출처 쿠키 전송과 iframe 간 캐시 공유는 아직 지원하지 않습니다.

0.42.0부터 `window.reportError(value)`와 `ErrorEvent`를 지원합니다. 이벤트 리스너와 타이머, 마이크로태스크에서 예외가 발생하면 실행한 함수의 소스 위치로 오류 공개 여부를 판단합니다. 같은 파일을 `crossorigin` 속성이 있는 경우와 없는 경우에 각각 불러와도 두 실행 기록을 구분합니다. 문자열 타이머는 문서에서 새로 컴파일한 스크립트로 처리합니다.

`script.src`는 문서의 기준 주소를 적용한 URL을 반환합니다. 예를 들어 `<script src="app.js#">`에서 `getAttribute("src")`는 원래 문자열을 반환하고 `src`는 끝의 `#`까지 포함한 전체 주소를 반환합니다. 오류 이벤트의 `filename`에서는 URL 조각을 제거합니다. 고정한 Chromium과 같은 동작이며 이 차이로 웹 표준 검사 2건이 실패합니다.

0.43.0부터 창에서 `PromiseRejectionEvent`를 지원합니다. 마이크로태스크가 끝날 때까지 거부된 Promise에 처리기가 없으면 DOM 작업 대기열에 알림을 넣습니다. 알림 전에 처리기를 붙이면 `unhandledrejection`을 보내지 않습니다. 알림이 끝난 뒤에 붙이면 원래 Promise와 거부 사유를 담은 `rejectionhandled`를 보냅니다. 교차 출처 일반 스크립트의 오류 정보 공개 여부도 확인합니다.

`<details>`의 `open` 속성을 여러 번 바꾸면 첫 상태와 마지막 상태를 담은 `toggle` 이벤트 하나로 합칩니다. 같은 이름을 가진 요소끼리 자동으로 닫는 동작과 접힌 내용의 화면 표시, 요약 클릭 처리는 아직 구현하지 않았습니다.

0.44.0에서는 [등대가 비치는 바다](examples/bitmap.html)에서 낮, 노을, 밤을 골라 풍경을 바꿀 수 있습니다. Canvas 2D에 그린 등대와 하늘 일부를 `createImageBitmap`으로 잘라 위아래로 뒤집고 물결을 그립니다. 페이지가 직접 만든 픽셀을 브라우저 창과 헤드리스 PNG에 표시합니다.

`ImageData`와 `ImageBitmap`, 창의 `atob`와 `btoa`를 지원합니다. `createImageBitmap`은 Blob, File, ImageData, ImageBitmap, HTMLImageElement, HTMLCanvasElement, OffscreenCanvas를 받을 수 있습니다. Rust 이미지 디코더로 PNG, JPEG, GIF, WebP, BMP의 첫 프레임을 읽습니다.

0.45.0의 [산을 건너는 케이블카](examples/atlas.html)에서 전경, 설산, 케이블카를 고르면 화면에 표시할 영역이 바뀝니다. Canvas에 그린 1,800 × 900 풍경을 절반 크기로 줄이거나 그중 900 × 450 영역을 실제 픽셀 크기로 보여 줍니다.

Canvas 2D는 HTMLCanvasElement, OffscreenCanvas, HTMLImageElement, ImageBitmap을 받는 세 가지 `drawImage` 호출 형식을 지원합니다. 같은 캔버스를 원본으로 쓰면 그리기 직전의 픽셀을 복사합니다. `imageSmoothingEnabled`를 끄면 가장 가까운 픽셀을, 켜면 주변 픽셀의 색과 투명도를 보간한 값을 씁니다. 단색 사각형의 채우기·테두리·지우기, 픽셀 읽기·쓰기, 직선 다각형 경로 채우기, 클리핑 영역 교차, 이동·회전·확대와 축소, 그리기 상태 저장과 복원, 전역 투명도 및 합성 연산 12개를 지원합니다.

0.46.0의 [연못의 비단잉어](examples/pond.html)는 `OffscreenCanvas`에 그린 그림을 PNG, JPEG, WebP 중 선택한 형식으로 저장합니다. 그 결과를 다시 디코딩해 화면에 표시하고 실제 파일 크기를 보여 줍니다.

HTML Canvas의 `toDataURL()`과 `toBlob()`, OffscreenCanvas의 `convertToBlob()`을 지원합니다. PNG가 기본값이며 JPEG는 투명한 영역을 검은색과 합성합니다. WebP는 현재 무손실 인코딩만 지원해 품질 설정을 바꿔도 손실 압축을 적용하지 않습니다. 인코딩 결과의 바이트와 크기는 Chromium과 다를 수 있습니다.

현재 창에서 `transferControlToOffscreen()`으로 그리기 제어권을 옮기면 이후 작업에서 화면을 갱신합니다. `transferToImageBitmap()`은 그린 픽셀을 넘기고 그리기 설정을 유지합니다. 그리기 컨텍스트가 없는 OffscreenCanvas는 `structuredClone`과 MessagePort의 전송 목록에 넣어 옮길 수 있습니다. Web Worker와 별도 스레드에서의 그리기, Chromium의 프레임 합성 타이밍은 아직 지원하지 않습니다.

0.47.0에서는 [연못 예제](examples/pond.html)의 저장 결과를 FileReader로 읽고 `new Image()`와 `decode()`로 복원합니다. `createImageBitmap`으로 만든 비트맵은 `bitmaprenderer` 컨텍스트의 `transferFromImageBitmap()`을 거쳐 화면에 표시됩니다. 전달한 비트맵은 닫혀서 너비와 높이가 0이 됩니다. `null`을 넘기면 캔버스 크기의 투명한 화면으로 바뀝니다.

Canvas에서 읽을 수 있는 이미지 원본은 지원하는 래스터 형식의 `data:` URL과 같은 출처의 HTTP(S) 이미지입니다. 리디렉션 도중 다른 출처를 거쳤거나 원본을 안전하게 확보하지 못한 경우 픽셀 접근을 차단합니다. HTML에서 읽은 이미지의 원본 보관 한도는 문서당 4 MB이고 스크립트에서 지정한 HTTP(S) 이미지의 다운로드 한도는 요청당 4 MB입니다. 교차 출처 이미지를 캔버스에 그린 뒤 읽기만 제한하는 동작, 이미지 CORS 설정, SVG를 Canvas에 그리기와 애니메이션 재생은 미구현입니다.

0.48.0의 [토성의 고리](examples/orbit.html)는 선형 그라디언트로 배경을, 방사형으로 행성의 명암을, 원뿔형으로 고리의 반사광을 그립니다. 호박색, 비취색, 보랏빛 중 하나를 고를 수 있습니다. 이 예제는 OffscreenCanvas에 두 배 크기로 그려 축소하고, 한 번 표시한 그림은 픽셀을 저장해 다시 사용합니다.

Canvas 2D의 `createLinearGradient`, `createRadialGradient`, `createConicGradient`와 `CanvasGradient.addColorStop`을 지원합니다. 사각형의 채우기와 테두리, 다각형 채우기에 적용할 수 있습니다. 같은 위치에 여러 색을 추가하면 경계가 생기며, 저장한 그리기 상태를 복원해도 그라디언트에 나중에 추가한 색이 반영됩니다. 두 색의 `color-mix()`와 `rgb(from …)` 채널 선택은 일부 구문만 해석합니다.

0.49.0의 [단청 꽃무늬](examples/tiles.html)에서는 하나의 타일을 바둑판과 마름모로 배치하거나 두 배로 확대할 수 있습니다. `arc()`로 원을 그린 뒤 `createPattern()`으로 타일을 반복합니다. 원본 이미지나 Canvas가 나중에 변경돼도 패턴의 픽셀은 유지됩니다. `CanvasPattern.setTransform()`을 호출하면 같은 패턴을 참조하는 채우기와 테두리에 다음 그리기부터 새 변환이 적용됩니다.

`repeat`, `repeat-x`, `repeat-y`, `no-repeat`을 지원하며 반복을 끈 축에서는 타일 밖을 투명하게 처리합니다. `getTransform()`으로 현재 좌표 변환의 사본을 얻고, `setTransform()`으로 2D 변환을 지정할 수 있습니다. `DOMMatrix`는 계수 6개, CSS `matrix()`와 기본 2D 이동·회전·확대에 한해 지원합니다. 3D 행렬과 일반 CSS 변환 목록은 지원하지 않습니다.

0.50.0의 [별을 따라가는 고래](examples/whale.html)는 `Path2D`의 SVG 경로 문자열로 고래를 그리고, 몸통 모양으로 안쪽 무늬를 잘라 냅니다. 3차 베지어 곡선에 점선을 적용해 별자리를 잇고, 2차 베지어 곡선과 타원으로 파도와 달빛을 표현합니다. 노을·한밤·새벽 중 하나를 골라 색을 바꿀 수 있습니다.

일반 Canvas와 현재 창의 OffscreenCanvas에서 `quadraticCurveTo()`, `bezierCurveTo()`, `ellipse()`, `arcTo()`, `roundRect()`와 `stroke()`를 지원합니다. 선 끝 모양, 모서리 연결, 마이터 한계, 점선의 간격과 시작 위치를 지정할 수 있습니다. `isPointInPath()`와 `isPointInStroke()`는 현재 경로와 별도로 만든 `Path2D`를 모두 받습니다. `DOMPoint`의 좌표 네 개와 `Path2D.addPath()`의 2D 변환을 지원합니다.

경로를 그릴 때 곡선을 작은 구간으로 나누고 픽셀 중심을 기준으로 채웁니다. 가는 선과 곡선 경계, 극단적인 배율에서는 Chromium과 결과가 다를 수 있습니다. 동영상을 원본으로 쓰는 그리기, WebGL은 미구현입니다. 안티앨리어싱, 색 관리와 보간 필터는 Chromium과 차이가 있습니다. 작업 프로세스의 메모리 한도 때문에 한 면은 최대 8,192픽셀, 픽셀 버퍼 하나는 최대 16 MiB로 제한합니다. 한 번에 화면으로 전달하는 변경된 Canvas와 이미지의 RGBA 데이터 합계는 최대 8 MiB입니다.

0.51.0의 [제주에서 보낸 엽서](examples/jeju.html)에서 한낮·해질녘·달밤을 고를 수 있습니다. 엽서 위의 한글과 영문은 Canvas에서 그립니다. 영문 제목의 너비를 재서 밑줄을 긋고 원형 소인의 글자 테두리를 회전해 그립니다.

Canvas와 현재 창의 OffscreenCanvas에서 `fillText()`, `strokeText()`, `measureText()`와 `reset()`을 지원합니다. `TextMetrics`에서 너비, 실제 윤곽과 글꼴 경계, em 높이, 기준선 위치를 읽을 수 있습니다. 정렬과 기준선, 글자와 단어 사이 간격, 커닝, 양방향 텍스트, 최대 너비와 그리기 변환을 처리합니다.

Canvas 기본 글꼴은 실행 파일에 포함한 Liberation, 나눔고딕, Noto Naskh Arabic입니다. 운영체제의 글꼴 탐색, 전체 CSS 글꼴 문법, 모든 언어의 글꼴 대체와 글자 묶음 선택은 지원하지 않습니다. 글꼴 굵기와 기울기는 포함한 글꼴에 따라 달라집니다. 글꼴 폭 설정은 저장되며 폭별 글꼴 선택은 미구현입니다. 글자 가장자리의 픽셀과 글꼴별 측정값은 Chromium과 다를 수 있습니다.

0.52.0의 [바다역 출발 안내](examples/platform.html)는 가상 열차 시간표입니다. 오전·오후·심야를 선택하면 출발 시각, 열차 번호, 승강장이 바뀝니다. 전광판용 숫자 글꼴을 HTML에 포함해 인터넷 연결 없이도 `FontFace.load()`로 읽고 Canvas에 그립니다.

현재 창에서 `new FontFace()`, `document.fonts`, `FontFaceSetLoadEvent`와 문서 내 `<style>`의 기본 `@font-face` 규칙을 지원합니다. 글꼴을 등록하고 불러온 뒤 일반 Canvas와 OffscreenCanvas에서 사용할 수 있습니다. TrueType, OpenType, WOFF 1, WOFF2 글꼴은 ArrayBuffer, 배열 뷰, `data:` URL, 같은 출처의 HTTP(S) URL로 전달할 수 있습니다. 한 파일의 크기는 최대 4,000,000바이트입니다.

0.53.0은 Canvas와 OffscreenCanvas에서 WOFF 1 글꼴을 읽습니다. 압축을 풀기 전과 후에 각각 4,000,000바이트 한도를 적용합니다. 유효하지 않은 형식 표시는 건너뛰고 로드에 실패하면 다음 URL을 시도합니다. 바다역 예제의 숫자 글꼴을 TTF에서 WOFF로 바꿔 2,104바이트에서 1,064바이트로 줄였습니다.

0.54.0부터 단일 글꼴이 들어 있는 WOFF2 파일도 지원합니다. 브라우저에서 Rust로 Brotli 압축을 풀고 글자 윤곽과 간격을 복원합니다. 바다역 예제의 숫자 글꼴은 WOFF2로 612바이트이며, 840 × 600에서 그린 결과가 이전 WOFF 1 버전과 일치합니다.

0.55.0에서는 문서의 글꼴 집합을 HTML 본문에도 연결했습니다. [한강 농구 리그](examples/scoreboard.html)의 숫자는 CSS로 지정한 WOFF2 글꼴입니다. 각 팀의 점수 버튼을 누르면 숫자와 점수 차가 바뀝니다. 글꼴을 추가하거나 이름을 바꾸거나 삭제하면 글자 폭과 줄바꿈을 다시 계산합니다.

0.56.0부터는 같은 출처의 `<link rel="stylesheet">`에 선언된 글꼴도 본문과 Canvas에 적용됩니다. CSS가 다른 경로로 리디렉션되면 최종 CSS 주소를 기준으로 글꼴을 찾습니다. 문서 상단에서 렌더링을 막는 CSS를 받는 동안 뒤따르는 일반 스크립트는 기다립니다.

0.57.0에서는 같은 출처의 CSS가 `@import`로 가져오는 글꼴과 `@media` 안의 글꼴도 사용합니다. 여러 단계로 불러오는 CSS는 안쪽 파일의 규칙부터 적용합니다. 순환 참조를 만나면 해당 경로의 요청을 중단합니다.

0.58.0에서는 페이지 스크립트가 `CSS.supports("display", "grid")`와 `CSS.supports("(display: grid) and (color: red)")`로 지원 여부를 확인할 수 있습니다. `CSS.escape()`는 문자열을 CSS 식별자로 쓸 수 있게 변환합니다. 문서 글꼴을 수집할 때 `@supports`와 `@import`의 `supports()` 조건을 확인합니다.

0.59.0은 일반 CSS, `@import`, `CSS.supports()`와 웹 글꼴 선택에 같은 글꼴 지원 목록을 사용합니다. 예를 들어 `@import "digits.css" supports(font-format(woff2) and font-tech(features-opentype)) screen;`은 화면에 표시할 때 두 조건을 모두 만족하면 스타일시트를 요청합니다. `@font-face`와 `new FontFace()`의 `src`에서 `tech()`로 여러 기술을 요구하면 모두 지원하는 URL만 시도합니다. 목록에 지원하지 않는 기술이 있거나 구문이 잘못되면 다음 후보로 넘어갑니다.

0.60.0부터 TTC와 WOFF2 컬렉션을 읽습니다. 예를 들어 `@font-face { font-family: Square; src: url("square.ttc") format(collection); }`을 쓰면 문서와 Canvas가 파일 안의 첫 번째 글꼴을 사용합니다. 다른 글꼴의 테이블 위치가 잘못된 경우에도 파일 전체를 거부하고 다음 URL을 시도합니다. `CSS.supports("font-format(collection)")`과 `@supports font-format(collection)`에서도 이 형식을 인식합니다.

0.61.0은 문서에서 사용할 웹 글꼴을 요청할 때 같은 이름의 후보를 너비, 기울기 각도, 굵기 순으로 비교합니다. Canvas와 `document.fonts.load()`도 이 순서를 따릅니다. 예를 들어 `font-stretch: 70% 80%`인 글꼴은 `condensed`에 해당하는 75%를 포함합니다. `oblique -10deg -5deg`처럼 음수 각도 범위도 쓸 수 있습니다. 스크립트 실행이 허용된 문서에서는 스타일시트를 읽자마자 모든 TrueType 후보를 다운로드하는 동작을 제거했습니다.

0.62.0에서는 페이지가 처음 열릴 때 `document.fonts.ready`가 창의 `load` 이벤트와 문서에서 쓰는 글꼴을 기다립니다. 예를 들어 숫자와 한글에 서로 다른 파일을 지정하고 숫자만 표시하면 숫자용 파일만 요청합니다. 이후 한글을 추가하고 `ready`를 다시 읽으면 변경된 레이아웃을 확인하고 새 글꼴이 준비될 때까지 기다립니다.

0.63.0에서는 `element.classList[0]`으로 첫 클래스 이름을 읽거나 `for…of`로 이름을 순회할 수 있습니다. `document.getElementsByClassName("card selected")`는 두 클래스가 모두 있는 요소를 문서 순서대로 반환합니다. 요소를 옮기거나 클래스를 바꾸면 이미 받아 둔 목록에도 반영됩니다.

0.64.0에서는 `element.children.banner`와 `element.children.namedItem("banner")`로 자식 요소를 찾을 수 있습니다. 일치하는 `id`가 여러 개면 첫 번째를 반환합니다. 일치하는 `id`가 없으면 HTML 요소의 `name`을 확인합니다. `getElementsByTagNameNS()`는 네임스페이스와 접두사를 뺀 태그 이름으로 SVG와 XML 요소도 조회합니다. 한글이 붙은 ID가 짧은 검색어에 잘못 일치하는 문제도 고쳤습니다.

0.65.0에서는 `const attrs = element.attributes`로 받아 둔 목록에서 속성을 추가하거나 삭제하면 순서와 길이가 즉시 바뀝니다. `attrs[0]`과 `getAttributeNode()`로 같은 속성을 읽으면 같은 `Attr` 객체를 받습니다. HTML과 SVG 속성의 접두사와 네임스페이스를 구분하고, 일반 `style` 속성을 바꾸면 화면에도 반영합니다. 0.69.0 기준으로 속성 관련 웹 표준 테스트 158건 중 154건이 통과합니다. 접두사 교체 3건은 고정한 Chromium에서도 같은 오류가 납니다. iframe 주소 처리 1건은 구현이 남아 있습니다.

0.66.0에서는 `select`와 `option`의 현재 선택과 기본값을 구분합니다. 옵션을 옮기거나 추가·삭제하면 `options`와 `selectedOptions`가 갱신됩니다. [두 가지 잉크](examples/palette.html)에서 잉크를 고르면 판화와 선택 표시가 함께 바뀝니다. 초기화를 누르면 폼의 기본 색으로 돌아갑니다. 이 예제는 직접 클릭을 스크립트로 처리합니다. 브라우저 기본 드롭다운과 키보드 조작은 아직 구현하지 않았습니다.

0.67.0에서는 필수 입력란이 비어 있거나 지정한 형식과 범위를 벗어나면 `checkValidity()`가 `false`를 반환합니다. `setCustomValidity()`로 오류를 지정하거나 지울 수 있고, 폼과 입력란의 `:valid`, `:invalid` 스타일도 바뀝니다. `requestSubmit()`은 검사를 통과하면 `submit` 이벤트를 보냅니다. 스크립트에서 직접 호출한 `requestSubmit()`의 서버 전송과 브라우저 기본 오류 말풍선은 아직 지원하지 않습니다. [폼 검사 범위와 한계](upstream/README.md#폼-유효성-검사)를 참고하세요.

0.68.0에서는 브라우저 창에서 제출 버튼을 누르거나 입력란에서 Enter를 누르면 폼을 검사하고 HTTP(S) GET 주소로 이동합니다. 제출을 취소하거나 검사에 실패하면 현재 페이지에 머뭅니다. `new FormData(form, submitter)`로 제출할 값을 읽고 `formdata` 이벤트에서 항목을 추가하거나 수정할 수 있습니다. 체크박스와 라디오 버튼은 클릭을 취소하면 이전 선택 상태로 돌아갑니다. [폼 데이터와 제출](upstream/README.md#폼-데이터와-제출)에서 실행 조건과 남은 작업을 확인할 수 있습니다.

0.69.0에서는 `attachShadow()`로 열린 루트와 닫힌 루트를 만들고 `slot`에 요소나 텍스트를 배정할 수 있습니다. `getRootNode()`는 현재 트리의 루트를 반환합니다. `{composed: true}`를 넘기면 호스트를 거슬러 올라가 최상위 루트를 찾습니다. 이 버전에서 JavaScript로 읽고 바꾸는 트리와 이벤트 경로를 구현했습니다. [섀도 DOM과 슬롯](upstream/README.md#섀도-dom과-슬롯)에 원본 비교 결과와 한계를 정리했습니다.

0.70.0에서는 슬롯에 배정된 요소와 텍스트를 화면에 그립니다. 배정된 노드가 없으면 슬롯의 대체 콘텐츠가 나타납니다. 각 섀도 루트 안의 `<style>`에 독립된 범위를 적용합니다. 스크립트를 꺼도 `<template shadowrootmode="closed">`와 `open`으로 선언한 내용을 표시합니다.

[섬으로 가는 배](examples/shadow.html)에서 **오는 편 보기**를 누르면 승선권의 노선과 출항 시각이 바뀝니다. 두 노선 중 하나를 `slot.assign()`으로 선택합니다. 닫힌 루트 안의 캔버스는 배의 방향을 바꾸고 해 질 녘 풍경을 그립니다.

```sh
./chromium-rust --file examples/shadow.html --width 840 --height 605 --screenshot ferry.png
```

0.71.0에서는 요소와 텍스트 범위의 위치를 `getBoundingClientRect()`와 `getClientRects()`로 읽을 수 있습니다. `DOMRect`, `DOMRectReadOnly`, `DOMRectList`와 일부 `offset*`, `client*`, `scroll*` 속성도 지원합니다. 기존 요소의 앞뒤나 내부에 HTML, 요소, 텍스트를 넣는 `insertAdjacentHTML()`, `insertAdjacentElement()`, `insertAdjacentText()`를 추가했습니다.

[새벽의 오름](examples/geometry.html)은 선택한 문장이 차지하는 각 줄의 위치를 측정해 강조 표시를 그립니다. **다음 문장**을 누르면 강조 영역이 이동합니다. **크게 읽기**를 누르면 글자가 커진 뒤 다시 배치된 줄에 맞춰 표시합니다.

```sh
./chromium-rust --file examples/geometry.html --width 840 --height 595 --screenshot reading.png
```

[위치 계산과 인접 삽입](upstream/README.md#위치-계산과-인접-삽입)에 원본 비교 범위, 웹 표준 테스트 결과와 미구현 항목을 정리했습니다.

0.72.0에서는 `element.style`로 CSS 선언을 바꾸고 `getComputedStyle()`로 그 결과를 읽을 수 있습니다. 저장해 둔 객체에도 클래스, 속성, CSS 변수 변경이 반영됩니다. [CSS 선언과 계산된 스타일](upstream/README.md#css-선언과-계산된-스타일)에 원본과 비교한 범위와 남은 차이를 정리했습니다.

[표지 색상 실험실](examples/cssom.html)에서 **밤**, **봄**, **노을**을 선택하면 표지의 CSS 변수가 바뀝니다. 화면에 적용된 글자색과 배경색으로 명암비를 다시 계산합니다.

```sh
./chromium-rust --file examples/cssom.html --width 840 --height 600
```

0.73.0에서는 `new CSSStyleSheet()`로 스타일시트를 만들고 `cssRules`로 규칙을 편집할 수 있습니다. 문서와 섀도 루트가 `adoptedStyleSheets`로 한 시트를 공유하면 규칙을 바꾸는 즉시 양쪽에 적용됩니다. [스타일시트 규칙과 공유](upstream/README.md#스타일시트-규칙과-공유)에 테스트 범위와 남은 차이를 기록했습니다.

[모래섬 인쇄소](examples/sheets.html)에서 **청록**, **주홍**, **남색**을 선택해 보세요. 서로 다른 섀도 루트에 그린 두 포스터의 잉크색이 함께 바뀝니다. 좁은 화면에서는 미디어 조건에 따라 포스터를 세로로 배치하고 그림의 높이를 줄입니다.

```sh
./chromium-rust --file examples/sheets.html --width 840 --height 620
```

0.74.0에서는 CSS 애니메이션이 보이는 탭에서 시간에 따라 움직입니다. 스크립트에서 `CSSKeyframesRule`의 키프레임을 추가하거나 삭제하고 `keyText`와 선언을 수정할 수 있습니다. 가상 시간으로 캡처할 때는 스크립트를 꺼도 지정한 시점의 프레임을 그립니다.

[달맞이 해안선](examples/animation.html)은 HTML과 CSS로 그린 열차가 8초마다 철교를 건넙니다. 두 번째 명령은 출발 4초 후의 장면을 저장합니다.

```sh
./chromium-rust --no-script --file examples/animation.html --width 840 --height 600
./chromium-rust --no-script --file examples/animation.html --width 840 --height 600 --virtual-time-budget=4000 --screenshot coast.png
```

0.75.0에서는 CSS 애니메이션과 전환이 시작되거나 끝날 때 페이지가 이벤트를 받습니다. 반복과 취소, `transitionrun`도 처리합니다. 요소의 `getAnimations()`와 이벤트의 `animation`을 통해 같은 CSS 효과를 확인할 수 있습니다.

0.76.0에서는 `Element.animate()`로 키프레임을 지정하고 `pause()`, `play()`, `finish()`로 재생을 제어할 수 있습니다. CSS 애니메이션과 전환에도 같은 메서드를 사용할 수 있습니다. 예를 들어 아래 코드는 요소를 오른쪽으로 100px 이동한 상태에서 멈춥니다.

```js
const box = document.querySelector("div");
const motion = box.animate({ marginLeft: ["0px", "200px"] }, { duration: 1000, easing: "linear" });
motion.pause();
motion.currentTime = 500;
```

`currentTime`과 `startTime`은 밀리초 단위입니다. 재생이 끝나면 `finished`가 해당 객체로 이행되고 다시 재생하면 새 Promise를 반환합니다.

0.77.0에서는 `Animation.effect`에서 같은 `KeyframeEffect` 객체를 다시 가져올 수 있습니다. `getTiming()`은 설정값을, `getComputedTiming()`은 현재 진행률, 반복 인덱스, 활성 시간과 종료 시각 등을 반환합니다. 위 예제에서 500ms 위치를 유지한 채 재생 시간을 늘리면 진행률과 화면 위치가 함께 바뀝니다.

```js
const effect = motion.effect;
console.log(effect.getComputedTiming().progress); // 0.5
effect.updateTiming({ duration: 2000 });
console.log(effect.getComputedTiming().progress); // 0.25
console.log(getComputedStyle(box).marginLeft);    // 50px
```

`new KeyframeEffect(target, frames, options)`와 `new Animation(effect, document.timeline)`으로도 효과를 만들 수 있습니다. 스타일을 바꾸지 않는 빈 효과에서는 재생 속도와 방향, 반복 시작점, 종료 지연도 계산합니다. 실제 속성을 그리는 효과는 반복 시작점 변경, 종료 지연, 무한 길이와 활성 시간이 0인 상태로의 전환에 제한이 있습니다. CSS 애니메이션과 전환에는 `updateTiming()`, 효과 교체, 재생 속도 변경과 `reverse()`를 지원하지 않습니다. 하위 트리 조회에도 제한이 있습니다. 스크립트가 만든 효과가 같은 요소의 CSS 애니메이션을 덮어쓸 수 있습니다.

0.78.0에서는 `getKeyframes()`로 각 키프레임의 속성과 계산된 위치를 읽을 수 있습니다. 스크립트로 만든 효과는 `setKeyframes()`로 키프레임을 교체하거나 `target`을 바꿔 다른 요소로 옮길 수 있습니다. 위 예제를 이어 실행하면 일시정지 위치는 500ms로 유지됩니다.

```js
effect.setKeyframes({ marginLeft: ["0px", "120px", "400px"] });
console.log(effect.getKeyframes().map(frame => frame.computedOffset)); // [0, 0.5, 1]
console.log(getComputedStyle(box).marginLeft); // 60px
effect.target = null; // 화면에서 효과를 분리
effect.target = box;  // 같은 위치에서 다시 표시
```

CSS 애니메이션에서는 규칙에 명시된 키프레임을 읽을 수 있습니다. CSS 효과의 대상 변경과 키프레임 교체, 전환의 키프레임 조회, 가상 요소 지정, 덧셈과 누적 방식의 합성 렌더링은 지원하지 않습니다.

0.79.0에서는 스크립트로 만든 애니메이션을 `cancel()`로 취소할 수 있습니다. 요소의 원래 스타일이 다시 나타나고 재생 시각은 `null`이 됩니다. 이전에 받아 둔 `finished`가 대기 중이면 `AbortError`로 거부됩니다. 같은 객체를 다시 재생하거나, 아래처럼 시각을 지정해 정지된 프레임을 표시할 수 있습니다.

```js
motion.oncancel = event => console.log(event.currentTime); // null
motion.cancel();
console.log(motion.playState);       // "idle"
motion.currentTime = 500;
console.log(motion.overallProgress); // 0.25
console.log(motion.playState);       // "paused"
```

`overallProgress`는 지연과 모든 반복을 포함한 전체 시간의 진행률입니다. CSS 애니메이션과 전환을 `cancel()`로 중단하는 기능과 임의 타임라인 재생은 지원하지 않습니다.

0.80.0에서는 `requestAnimationFrame()`을 호출하지 않은 페이지에서도 `document.timeline.currentTime`이 갱신됩니다. 같은 타이머 콜백과 그 직후의 마이크로태스크에서는 같은 시각을 읽습니다. 예를 들어 로드 직후 250ms 타이머로 애니메이션을 취소하면 가상 시간에서 `cancel` 이벤트의 `timelineTime`도 약 250ms입니다. 프레임 사이의 시각은 60Hz를 가정해 추정합니다.

0.81.0에서는 스크립트로 재생이나 일시정지를 요청하면 `pending`으로 준비 상태를 확인하고 `ready`로 해당 작업의 완료를 기다릴 수 있습니다. 애니메이션을 끝까지 이동했다가 같은 작업 안에서 되돌리면 완료 알림을 보내지 않습니다. `finish()`를 직접 호출하면 즉시 완료를 확정합니다.

```js
const slide = box.animate({ marginLeft: ["0px", "200px"] }, 1000);
slide.ready.then(() => console.log(slide.pending)); // false
slide.finished.then(() => console.log("재생 완료"));
slide.onfinish = event => console.log(event.currentTime); // 1000
```

재생 준비 중에 `cancel()`을 호출하면 대기 중이던 `ready`와 `finished`가 차례로 `AbortError`로 거부됩니다. 준비 작업은 현재 DOM 작업 대기열에서 처리하며, 실제 화면의 첫 프레임에 맞춰 시작 시각을 정하는 동작은 아직 차이가 있습니다.

0.82.0에서는 스크립트로 만든 애니메이션의 `effect`를 바꾸거나 `null`로 분리할 수 있습니다. 다음 예제에서는 일시정지한 위치가 500ms로 유지됩니다. 새 효과는 2초 동안 100px에서 300px까지 이동하므로 500ms에서 왼쪽 여백은 150px입니다.

```js
const tile = document.body.appendChild(document.createElement("div"));
const move = tile.animate({ marginLeft: ["0px", "200px"] }, 1000);
move.pause();
move.currentTime = 500;
const original = move.effect;
move.effect = new KeyframeEffect(tile, { marginLeft: ["100px", "300px"] }, 2000);
console.log(getComputedStyle(tile).marginLeft); // 150px
move.effect = null;
move.effect = original;
console.log(getComputedStyle(tile).marginLeft); // 100px
```

다른 애니메이션에 연결된 효과를 가져오면 이전 애니메이션의 `effect`가 `null`로 바뀝니다. 지속 시간이 0인 효과도 `fill`에 따라 시작 전이나 종료 후에 스타일을 적용합니다.

0.83.0에서는 스크립트로 만든 애니메이션의 재생 속도와 방향을 바꿀 수 있습니다. `playbackRate`에 값을 대입하면 즉시 반영됩니다. 재생 중에 `updatePlaybackRate()`를 호출하면 `ready`가 이행될 때 새 속도를 읽을 수 있습니다. 그 전에 `reverse()`를 호출하면 마지막으로 요청한 속도의 방향을 뒤집습니다.

```js
const marker = document.body.appendChild(document.createElement("div"));
const run = marker.animate({ marginLeft: ["0px", "200px"] },
                           { duration: 1000, fill: "both" });
run.currentTime = 800;
run.updatePlaybackRate(2);
run.reverse();
run.ready.then(() => console.log(run.playbackRate)); // -2
run.finished.then(() => console.log(run.currentTime)); // 0
```

가상 시간으로 이 예제를 실행하면 왼쪽 여백은 160px에서 출발해 100ms마다 40px씩 줄어듭니다. 배속을 0으로 설정하면 재생 위치가 유지됩니다. `timeline`에 `null`을 대입해 문서 시계를 분리하고 `document.timeline`으로 다시 연결할 수도 있습니다. 일시정지 상태에서는 분리 중에도 설정한 위치를 유지합니다.

0.84.0에서는 `currentTime`과 `startTime`에 숫자, 밀리초, 초 단위의 CSS 값을 지정할 수 있습니다. 아래 예제는 1초 동안 200px 이동하는 요소를 750ms에서 정지시킵니다.

```js
const target = document.body.appendChild(document.createElement("div"));
const animation = target.animate({ marginLeft: ["0px", "200px"] }, 1000);
animation.pause();
const position = CSSNumericValue.parse("0.75s");
animation.currentTime = position;
console.log(position.to("ms").value);               // 750
console.log(getComputedStyle(target).marginLeft); // 150px
```

`CSS.ms(750)`, `CSS.s(0.75)`, `new CSSUnitValue(750, "ms")`도 같은 위치를 가리킵니다. 문서 타임라인에서 백분율이나 각도를 시간으로 지정하면 `TypeError`가 발생합니다. 0.85.0부터는 시간으로 환산할 수 있는 수식도 지정할 수 있습니다.

```js
const delay = CSS.ms(50);
const offset = new CSSMathProduct(new CSSMathSum(CSS.s(0.25), delay), 2);
console.log(offset.to("ms").value); // 600
delay.value = 125;
console.log(offset.to("ms").value); // 750
const parsed = CSSNumericValue.parse("calc(1s - 2 * (50ms + 75ms))");
console.log(parsed.to("ms").value); // 750
```

수식은 피연산자를 참조합니다. `delay.value`를 바꾸면 다음 계산부터 새 값이 쓰입니다. 이미 정지한 애니메이션을 새 위치로 옮기려면 `animation.currentTime = offset`을 다시 실행하세요. 상대 길이와 절대 길이가 섞인 수식은 문맥 없이 픽셀 값으로 변환할 수 없습니다.

이미 재생 중인 애니메이션은 일시정지 요청 직후에도 시작 시각을 유지합니다. `await animation.ready`로 정지 완료를 기다리면 `startTime`이 `null`이 됩니다. `startTime`에 직접 `null`을 지정하면 대기 중인 요청을 마치고 현재 위치를 유지합니다.

0.86.0에서는 `CSSStyleValue.parse()`와 `parseAll()`이 속성 이름에 맞춰 값을 검사합니다. 요소의 `attributeStyleMap`과 CSS 규칙의 `styleMap`에서 선언을 읽고 수정할 수 있습니다. `computedStyleMap()`은 계산된 스타일을 읽기 전용으로 제공합니다.

```js
const box = document.createElement("div");
document.body.appendChild(box);
const map = box.attributeStyleMap;
map.set("width", CSSStyleValue.parse("width", "40px"));
const width = map.get("width");
width.value = 80;
console.log(box.style.width); // 40px
map.set("width", width);
console.log(box.computedStyleMap().get("width").value); // 80
map.set("transition-duration", "1s", CSS.s(2));
console.log(map.getAll("transition-duration").join(", ")); // 1s, 2s
```

`map.get()`으로 읽은 값을 고치면 해당 객체만 바뀝니다. `map.set()`으로 다시 지정하면 요소에 반영됩니다. 너비가 50%인 요소의 경우 `computedStyleMap().get("width")`가 백분율을 유지할 때 `getComputedStyle()`은 레이아웃에서 정한 픽셀 너비를 반환할 수 있습니다.

0.87.0에서는 `customElements.define()`으로 등록한 클래스가 문서에 이미 있는 요소에도 적용됩니다. 아래 예제는 `size` 속성이 바뀔 때마다 초록색 막대의 너비를 조절합니다. 실행 후 탭 제목은 `80px`입니다.

```html
<!doctype html><style>length-bar { display: block; height: 10px; background: green }</style>
<length-bar size="20"></length-bar>
<script>
class LengthBar extends HTMLElement {
  static observedAttributes = ["size"];
  attributeChangedCallback(name, oldValue, value) {
    this.attributeStyleMap.set("width", CSS.px(Number(value)));
  }
}
customElements.define("length-bar", LengthBar);
const bar = document.querySelector("length-bar");
bar.setAttribute("size", "80");
document.title = getComputedStyle(bar).width;
</script>
```

`whenDefined()`로 등록을 기다리고 `get()`과 `getName()`으로 이름과 생성자를 찾을 수 있습니다. 분리된 하위 트리에는 `upgrade()`를 사용할 수 있습니다. 같은 문서 안에서 `moveBefore()`로 요소를 옮기면 포커스가 유지됩니다. 요소에 `connectedMoveCallback()`이 있으면 이동 시 이 메서드를 호출합니다. 별도 창과 문서 사이의 동작, 폼 연동과 ShadowRoot별 레지스트리는 아직 불완전합니다.

스크립트를 켜고 [달맞이 해안선](examples/animation.html)을 열면 열차가 철교를 건널 때마다 반복 횟수가 탭 제목에 표시됩니다. 아래 명령으로 17초 후 제목에 ‘2회 운행’이 표시되는지 확인할 수 있습니다.

```sh
./chromium-rust --headless --file examples/animation.html --virtual-time-budget=17000
```

[남산 달리기 기록](examples/results/index.html)은 JavaScript 코드 없이 실행됩니다. `results.css`가 WOFF2와 OpenType 기능 지원 여부를 확인한 뒤 `digits.css`를 가져옵니다. 여기서 숫자 글꼴을 불러옵니다. 로컬 HTTP 서버에서 실행하려면 패키지 디렉터리에서 `python3 -m http.server 8765 --bind 127.0.0.1 --directory examples/results`를 실행하고 다른 터미널에서 `./chromium-rust http://127.0.0.1:8765/index.html`을 실행하세요.

일반 CSS의 글꼴 조건은 스크립트를 꺼도 적용됩니다. 스크립트를 끄면 Blitz의 기본 로더가 지원하는 형식만 사용할 수 있으며 쓰지 않는 글꼴도 요청할 수 있습니다. 문서당 최대 64개, 압축 해제 후 합계 16,000,000바이트의 글꼴을 전달합니다. `font-tech()`은 현재 `features-opentype`과 `variations`만 인식합니다. 가변 글꼴 축 제어에는 제한이 있습니다. 컬렉션에서 URL 조각으로 다른 글꼴 선택, 로컬 글꼴 검색, 교차 출처 글꼴과 Chromium의 글꼴 검증기 전체는 미구현입니다. 신뢰할 수 있는 글꼴로만 테스트하세요.

## 실행 패키지

Linux x86-64와 glibc가 필요합니다. 창은 X11 또는 XWayland에서 엽니다. 압축을 풀고 다음 명령을 실행하세요. 두 실행 파일은 같은 디렉터리에 두세요.

```sh
./chromium-rust --file examples/sample.html
```

한글과 세 칸짜리 Flexbox가 표시되고 JavaScript로 계산한 값이 12가 됩니다. 버튼을 누르면 같은 문서 안에서 클릭 횟수가 증가합니다.

외부 모듈 예제는 HTTP 서버가 필요합니다. 예를 들어 패키지 디렉터리에서 다음 명령으로 로컬 서버를 실행할 수 있습니다. Python은 이 예제 파일을 제공하는 데만 사용합니다.

```sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory examples/modules
```

다른 터미널에서 `./chromium-rust http://127.0.0.1:8765/index.html`을 실행하면 됩니다. `--file`로 연 문서는 로컬 파일을 모듈로 가져올 수 없습니다.

```sh
./chromium-rust
./chromium-rust --temporary
./chromium-rust --file examples/response.html
./chromium-rust --file examples/numbers.html
./chromium-rust --file examples/format.html
./chromium-rust --file examples/events.html
./chromium-rust --file examples/palette.html --width 840 --height 560 --screenshot palette.png
./chromium-rust --file examples/scoreboard.html --width 840 --height 600 --screenshot scoreboard.png
./chromium-rust --file examples/platform.html --width 840 --height 600 --screenshot platform.png
./chromium-rust --file examples/jeju.html --width 840 --height 600 --screenshot jeju.png
./chromium-rust --file examples/dom.html
./chromium-rust --file examples/mutations.html
./chromium-rust --file examples/parser.html
./chromium-rust --file examples/timers.html --screenshot timers.png --virtual-time-budget=1000
./chromium-rust --file examples/frames.html
./chromium-rust --file examples/frames.html --screenshot frames.png --virtual-time-budget=1000 --width=840 --height=590
./chromium-rust --headless --file examples/sample.html
./chromium-rust --file examples/sample.html --screenshot page.png --width 1280 --height 800
./chromium-rust --no-script --headless --file examples/sample.html
./chromium-rust --file examples/responsive.html --width 960 --height 640 --screenshot wide.png
./chromium-rust --file examples/responsive.html --width 960 --height 1040 --device-scale-factor 2 --screenshot narrow.png
```

- 주소를 인수로 지정할 때는 `http://` 또는 `https://`를 포함하세요. 창에서는 여러 주소를 탭으로 열 수 있습니다.
- `--headless`는 창 없이 문서 제목과 본문 텍스트를 출력합니다. `--screenshot`은 현재 문서 영역을 PNG로 저장합니다. 두 모드 모두 디스플레이 연결 없이 동작합니다.
- `--virtual-time-budget`은 헤드리스 또는 스크린샷 모드에서 실행할 타이머와 프레임의 마감 시점을 밀리초로 지정합니다. 리소스 로딩을 기다린 뒤 가상 시간 0부터 마감 시점까지의 콜백을 순서대로 실행합니다. 기본값 0에서는 지연 시간이 0인 타이머만 대상입니다. 타이머 실행과 프레임 갱신 횟수를 합쳐 한 번에 4,096개를 넘기면 오류로 종료합니다.
- `--device-scale-factor`는 웹 페이지의 기본 픽셀 배율을 0.5부터 4까지 지정합니다. 기본값은 1입니다. 너비 960픽셀에 배율 2를 지정하면 문서의 CSS 너비는 480픽셀입니다. 창의 도구 모음은 별도로 그립니다.
- `--file`은 지정한 HTML 파일을 읽습니다. 상대 경로로 다른 로컬 파일을 읽는 기능은 없습니다.
- 일반 문서의 기본 글꼴은 `/usr/share/fonts` 아래에서 읽습니다. Debian 계열에서는 `fonts-liberation2`, `fonts-dejavu-core`, 한글용 `fonts-noto-cjk`를 권장합니다. TLS 인증서 묶음은 `SSL_CERT_FILE` 또는 `/etc/ssl/certs/ca-certificates.crt`에서 읽습니다.
- `./install.sh`를 실행하면 사용자 앱 메뉴에 등록하고 두 실행 파일을 `~/.local/bin`에 설치합니다. 라이선스 파일은 `$XDG_DATA_HOME/chromium-rust/licenses`에 복사하며 기본 경로는 `~/.local/share/chromium-rust/licenses`입니다. 같은 이름의 이전 버전을 덮어씁니다. 기본 브라우저 설정은 변경하지 않습니다.

## 탐색과 저장

| 동작 | 단축키 |
| --- | --- |
| 주소창 선택, 붙여넣기 | Ctrl+L, Ctrl+V |
| 새 탭, 탭 닫기, 닫은 탭 복원 | Ctrl+T, Ctrl+W, Ctrl+Shift+T |
| 탭 전환 | Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1~9 |
| 뒤로, 앞으로, 시작 화면 | Alt+←, Alt+→, Alt+Home |
| 새로고침 | Ctrl+R 또는 F5 |
| 북마크 전환, 북마크 목록, 방문 기록 | Ctrl+D, Ctrl+B, Ctrl+H |
| 확대, 축소, 원래 크기 | Ctrl++, Ctrl+-, Ctrl+0 |

시작 화면에서 검색 서비스 이름을 누르면 Google, 네이버, YouTube 순으로 바뀝니다. 주소창에 입력한 검색어도 선택된 서비스로 전송됩니다. 한글 조합 입력에는 제약이 있으므로 한글을 입력할 때는 붙여넣기를 이용하세요.

인수 없이 실행하면 기본 프로필을 엽니다. 정상 종료 시 탭 주소, 선택한 탭, 북마크, 최근 방문 주소 최대 100개, 테마와 검색 설정을 `$XDG_DATA_HOME/chromium-rust/rust-engine/default/session.json`에 평문으로 저장합니다. 기본 데이터 경로는 `~/.local/share`입니다. 기존 Chromium 프로필과는 별개입니다.

`--profile 이름`으로 프로필을 구분할 수 있습니다. URL만 인수로 주거나 `--temporary`, `--file`을 사용하면 세션을 디스크에 저장하지 않습니다. 임시 프로필로 실행해도 사이트 또는 네트워크에는 접속 기록이 남을 수 있습니다.

## 소스에서 빌드

Rust 1.101.0에서 확인했습니다. Boa와 Parley가 서로 다른 ICU4X 버전을 사용하므로 두 Cargo 프로젝트의 잠금 파일을 각각 유지합니다. 최상위에서 `cargo run`만 실행하면 JavaScript 실행 파일이 준비되지 않습니다.

```sh
./build.sh
./target/release/chromium-rust --file examples/sample.html
cargo test --workspace --locked
cargo test --workspace --locked --manifest-path script/Cargo.toml
PATH="" ./target/release/chromium-rust --headless --file examples/sample.html
```

## 구현 범위

| 영역 | 구현 | 주요 제약 |
| --- | --- | --- |
| 데스크톱 | x11rb, Rust로 작성한 탭과 주소창, 세션 관리 | Linux X11, 입력기와 접근성 지원 제한 |
| HTML 및 CSS | Blitz, html5ever, [Stylo 수정본](upstream/README.md#stylo-수정본), Taffy | 복잡한 레이아웃과 동적 웹 앱에서 표시 차이 발생 가능 |
| 글꼴 및 그래픽 | Parley, HarfRust, Skrifa, 저장소의 Blitz 그리기 모듈과 Blink 계산 코드, Vello CPU | GPU 합성, WebGL, 동영상 재생 미지원 |
| JavaScript | 별도 Rust 프로세스에서 Boa 실행 | 일반 스크립트, 일부 교차 출처 모듈, 일부 이벤트 |
| 네트워크 | ureq, rustls, RustCrypto, HTTP(S) 탐색, GET 양식 | 문서 8 MB, 개별 리소스 5 MB 한도, POST 미지원 |

`src/engine.rs`에서 문서를 파싱하고 배치한 뒤 `paint/`의 Rust 코드로 그립니다. 저장소에 포함한 blitz-paint 0.3.0-beta.8의 출처와 변경 범위는 [그리기 모듈 안내](paint/README.md)를 참고하세요. C++ 컴파일러는 선택적 원본 비교 도구에서만 사용합니다. `src/script.rs`와 `script/src/main.rs`가 문서별 JavaScript 실행 환경과 DOM 변경을 연결합니다. 파서가 트리 변경을 전송할 때 새 속성, 텍스트 등에 4 MB 예산을 적용합니다. 동기화하는 요소는 분리된 요소까지 문서당 누적 16,384개, 트리 깊이는 512단계로 제한합니다. 문서별 실행 프로세스의 누적 CPU 시간은 2초, 주소 공간은 512 MiB로 제한합니다.

`document.title`, `getElementById`, 태그·클래스·ID, 일부 속성 선택자와 하위 요소를 찾는 `querySelector` 및 `querySelectorAll`, `textContent`, `innerText`, 일부 스타일 변경, `onclick`과 `addEventListener('click', …)`를 지원합니다. 다른 출처의 스크립트, 외부 import map, 실시간 DOM 전체와 섀도 루트의 외부 스타일시트, Fetch API 전체, 확장 프로그램, DevTools는 구현되지 않았습니다. Chromium의 전체 웹 표준 테스트나 보안 검증을 통과한 버전이 아닙니다.

`Event`, `CustomEvent`, `EventTarget`과 `dispatchEvent`를 지원합니다. 문서에 연결된 요소는 창, 문서와 상위 요소를 거쳐 이벤트를 전달합니다. `capture`, `once`, `passive`, `signal`을 처리하며 `AbortController.abort()`로 등록한 리스너를 취소할 수 있습니다. 사용자 클릭에서 `preventDefault()`를 호출하거나 인라인 `onclick`에서 `false`를 반환하면 링크 이동과 폼 제출을 취소합니다. 클릭은 기본 Event로 전달하므로 마우스 좌표나 포인터 속성은 제공하지 않습니다. 이벤트를 전달하는 도중 대상이 이동하면 현재 이벤트는 이전 경로를 끝까지 따라가고 다음 이벤트부터 새 경로를 사용합니다.

`appendChild`, `insertBefore`, `replaceChild`, `removeChild`, `append`, `prepend`, `replaceChildren`, `before`, `after`, `replaceWith`, `remove`와 `DocumentFragment`를 지원합니다. `children`과 `childNodes`는 기존 참조에서도 변경을 보여 줍니다. `querySelectorAll` 결과는 조회 당시의 목록입니다. 속성 변경 중 화면에 반영되는 범위는 ID, 클래스, 일부 일반 속성과 `style` 객체의 문자열 값입니다. 문서 루트 교체와 동적 스크립트 로딩은 지원하지 않습니다.

`MutationObserver`는 자식 목록, 텍스트, 속성 변경을 모아 마이크로태스크에서 전달합니다. `takeRecords()`와 `disconnect()`로 대기 중인 기록을 가져오거나 관찰을 중단할 수 있습니다. `Range`의 텍스트 경계는 UTF-16 단위입니다. `innerHTML`과 `outerHTML`로 HTML 조각을 파싱하고 `DOMParser`로 분리된 문서를 만들 수 있습니다. XML과 네임스페이스는 일부만 지원합니다. 페이지의 스크립트는 파싱 후 실행하므로 파싱 도중 발생한 변경을 관찰할 수 없습니다.

스크립트 실행 시점에 창의 `innerWidth`, `innerHeight`, `devicePixelRatio`와 이미지의 `src`, `currentSrc`, `srcset`, `sizes`, `naturalWidth`, `naturalHeight`를 읽을 수 있습니다. 스크립트에서 이미지 속성을 바꾸어 다시 요청하는 기능은 아직 없습니다.

`document.currentScript`와 `document.scripts`를 지원합니다. 문서에 추가한 인라인 일반 스크립트는 동기적으로 실행하며, `innerHTML`로 추가한 스크립트는 실행하지 않습니다. 모듈 스크립트는 기본적으로 HTML 파싱 뒤에 실행합니다. 정적 import와 재수출, 동적 `import()`, `import.meta.url`, `import.meta.resolve()`와 JSON 가져오기의 `with { type: "json" }`을 지원합니다. 외부 모듈은 허용된 HTTP(S) 출처에서 문서당 최대 32번 요청합니다. 응답은 파일당 최대 1 MB이며 MIME 유형을 확인하고 UTF-8로 디코딩합니다. 파일 접근과 소켓 연결은 스크립트 실행 프로세스에서 허용하지 않습니다. HTTP(S) 요청은 브라우저 프로세스가 문서 출처를 검사한 뒤 처리합니다.

정적 및 동적 모듈 가져오기와 `import.meta.resolve()`에 같은 규칙을 사용합니다. `imports`에서 개별 이름과 경로 접두사를 매핑하고 `scopes`에서 참조하는 스크립트 URL에 따라 규칙을 지정할 수 있습니다. `URL` 생성자와 `URL.parse()`, `URL.canParse()`, 주소 구성 요소의 조회와 변경을 지원합니다. `URLSearchParams`는 중복 키, 값으로 한정한 검색과 삭제, 정렬, 반복 중 변경, 폼 인코딩을 지원합니다. `FormData`에 문자열과 `Blob`, `File`을 넣고 읽을 수 있습니다. 메모리에서 만든 파일은 폼에 담아 전송할 수 있습니다. HTML 폼에서 값을 자동으로 가져오거나 디스크에서 파일을 선택하는 기능은 아직 없습니다.

`Blob`과 `File`에서 `slice()`, `text()`, `arrayBuffer()`, `bytes()`를 지원합니다. 파일 이름은 데이터의 일부로만 취급하며 사용자 디스크의 경로로 열지 않습니다. `FileReader`의 읽기, 취소, 진행 이벤트와 `TextEncoder.encodeInto()`, `TextDecoder`의 연속 디코딩을 구현했습니다. 이 문자 변환 API에 공유 버퍼를 넘기면 고정한 Chromium 버전과 같이 TypeError가 발생합니다.

`ReadableStream`의 기본 리더와 호출자가 버퍼를 넘기는 BYOB 리더, 비동기 반복, `tee()`를 지원합니다. 바이트 스트림의 읽기 요청에 넘긴 배열 버퍼는 분리되므로 결과의 `value`에서 새 뷰를 받아 사용하세요. `TransformStream`에서 변환한 데이터를 다른 스트림으로 전달할 때 목적지에 여유가 생기면 다음 읽기가 진행됩니다. 문서 간 스트림 전송은 아직 지원하지 않습니다.

`MessageChannel`과 `structuredClone()`으로 문서 안에서 일반 객체, 배열, 날짜, 파일, 바이트 버퍼와 뷰를 복사하거나 버퍼와 포트를 이전할 수 있습니다. 모든 객체 형식, 다른 문서와의 통신, Web Worker는 지원하지 않습니다.

`DOMException`의 이름과 메시지, 기존 오류 코드 및 상수와 `Error.isError()`를 지원합니다. 쿼리를 지울 때 일부 주소의 끝 공백 처리와 예외 스택에서 웹 표준 테스트의 기대값과 다른 결과가 있습니다. [검증 결과](upstream/README.md#검증)에서 Chromium과의 차이를 확인할 수 있습니다.

문서의 `readyState`, `readystatechange`, `DOMContentLoaded`, 창의 `load`를 일부 지원합니다. 외부 일반 스크립트는 허용된 HTTP(S) 출처에서 문서당 최대 16개, 각각 1 MB까지 가져옵니다. 외부 스크립트의 `integrity` 속성과 모듈의 import map에 지정한 SHA-256, SHA-384, SHA-512 해시를 디코딩 전에 확인합니다. `--no-script`는 스크립트 로드와 실행을 비활성화합니다. 완전한 CSP 또는 SRI 검증은 제공하지 않습니다.

타이머 API는 `setTimeout`, `setInterval`, `clearTimeout`, `clearInterval`을 지원합니다. `queueMicrotask`와 Promise 작업은 타이머 콜백이 끝날 때마다 실행합니다. `performance.now()`는 문서의 JS 실행 환경을 만든 뒤 경과한 시간을 밀리초로 돌려줍니다. 실제 창의 시간 간격은 화면을 그리는 비용과 프로세스 통신에 따라 달라질 수 있습니다. 백그라운드 탭의 타이머 제한과 문자열 콜백의 콘텐츠 보안 정책 검사는 구현하지 않았습니다.

`requestAnimationFrame`과 `cancelAnimationFrame`은 같은 프레임 안에서의 취소와 다음 프레임 예약을 지원합니다. 프레임 간격은 Chromium의 기본값 16,666µs입니다. 실제 모니터의 수직 동기 신호는 사용하지 않습니다. `document.timeline.currentTime`은 마지막으로 실행한 프레임의 시각을 나타냅니다. `document.hidden`, `visibilityState`, `visibilitychange`는 탭 전환에 연동됩니다. `getElementsByTagName`은 JS에 전달된 노드에서 찾은 결과를 배열로 반환합니다. 동적인 HTMLCollection과 전체 Web Animations API는 지원하지 않습니다.

`window.matchMedia`에서 `matches`, `media`, `onchange`, `addListener`와 `removeListener`, `change` 이벤트 등록과 해제를 지원합니다. 창의 크기 변경과 미디어 조건 변경은 다음 프레임에 순서대로 전달됩니다. 미디어 쿼리 객체는 별도의 리스너 목록을 사용하며 중첩 문서를 지원하지 않습니다. CSS 스타일시트는 Stylo가 판정하며, 일부 쿼리와 기기 특성에서 JavaScript 결과와 차이가 있을 수 있습니다. 현재 화면 설정은 밝은 테마, 마우스 입력과 일반 색상 범위를 가정합니다.
