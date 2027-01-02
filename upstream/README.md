# 원본 추적 및 검증

기준은 Linux용 [Chromium 156.0.8078.159](https://github.com/chromium/chromium/tree/cabfd9f86d24cac5d80b14fe5922086df8517f4d)입니다. 이 태그의 DEPS가 지정한 [V8](https://github.com/v8/v8/tree/4d0da82b9233131707db95a3a965a30e653f2688)과 [Skia](https://github.com/google/skia/tree/964be38291b5e4b795b8e1f8c6dbefc3b6705117) 커밋을 사용합니다. WOFF 1 비교에는 같은 DEPS의 [OpenType Sanitizer](https://github.com/khaledhosny/ots/tree/46bea9879127d0ff1c6601b078e2ce98e83fcd33)를 사용합니다. V8 수치 비교에서 참조할 [fast_float](https://github.com/fastfloat/fast_float/tree/b0ab987b3dfdde13fa1915f65ef2a5c068d9208c)과 [Dragonbox](https://github.com/jk-jeon/dragonbox/tree/beeeef91cf6fef89a4d4ba5e95d47ca64ccb3a44)는 DEPS에 고정된 버전입니다.

## 원본 확보

현재 체크섬 목록에는 원본 소스, 라이선스와 테스트 등 3,725개 파일이 있습니다.

`./upstream/fetch.sh ../reference`로 아래 구현과 관련된 공식 미러의 파일과 테스트를 가져옵니다. `SHA256SUMS`로 리비전별 파일 내용을 검사합니다. 이 파일들은 Rust 빌드나 실행에 필요하지 않습니다.

전체 범위를 조사할 때는 `./upstream/source-archive.sh ../archive`로 [Debian 소스 패키지](https://deb.debian.org/debian/pool/main/c/chromium/chromium_156.0.8078.159-1.dsc)의 orig 아카이브를 받아 체크섬을 검증하고 C++ 및 관련 파일을 추출합니다. 673,388,456바이트의 압축 파일에서 .cc와 .cpp 파일 106,342개를 확인했습니다. 이 수에는 테스트와 외부 라이브러리가 포함됩니다. Debian이 일부 파일을 제외하므로 공식 저장소 전체의 파일 수나 이식 진척률로 해석할 수 없습니다.

## JavaScript 실행기 수정

0.22.1부터 [Boa 0.22.0의 Rust 소스와 수정 기록](../script/boa_engine/PATCH.md)을 포함합니다. 쓰기 크기를 계산하는 JavaScript 콜백이 다른 함수에서 예외를 받았을 때, Boa의 `handle_throw`가 호출 스택을 잘못 복원해 바깥 함수 호출이 실패하는 문제를 고쳤습니다. 회귀 검사는 콜백 오류 객체의 동일성과 호출 전후 인수를 모두 확인합니다. 이 수정은 V8 이식 범위에 포함하지 않습니다.

## Stylo 수정본

0.59.0부터 [Stylo 0.26.0](https://github.com/servo/stylo/tree/f8f9c17694db43ca9fa87c167ff2b0e482ddc846/style)의 배포 소스를 `vendor/stylo`에 포함합니다. [MPL 2.0](STYLO-LICENSE-MPL-2.0)이 적용됩니다. Cargo는 루트의 `[patch.crates-io]` 설정을 통해 Blitz에서도 이 수정본을 사용합니다. 이 라이브러리는 Rust로 작성된 CSS 엔진입니다. 해당 배포본의 소스 분량은 Chromium 이식 실적에 포함하지 않습니다.

- `Cargo.toml`에서 브라우저와 실행기가 함께 쓰는 `blink-font-support`를 의존성에 추가합니다.
- `stylesheets/supports_rule.rs`에서 Servo 빌드의 `font-format()`과 `font-tech()` 판정을 연결합니다. `font_face.rs`에서는 `tech()`를 해석하고 지원하지 않는 글꼴 후보를 제외합니다.
- 0.74.0에서 `servo/animation.rs`는 이름에 대응하는 키프레임이 사라지면 해당 효과를 취소하고 스타일을 다시 계산합니다. 여러 애니메이션을 적용한 요소에서는 첫 번째 효과를 갱신한 뒤 나머지도 확인합니다.
- 0.76.0에서 같은 파일에 효과 식별자와 문서 시각을 기준으로 한 재생 위치 계산을 추가했습니다. 탐색 시 지연 시간과 반복 방향을 반영하고, 긴 시간 간격은 반복 횟수를 한 번에 계산합니다.
- 0.77.0에서 `servo/animation.rs`의 전환 시간 함수를 Blitz에서 읽어 JavaScript에 전달할 수 있도록 했습니다.
- [crates.io 배포 파일](https://static.crates.io/crates/stylo/stylo-0.26.0.crate)을 따로 받아 `python3 upstream/check-vendor.py /path/to/stylo-0.26.0.crate`로 확인할 수 있습니다. SHA-256을 확인한 뒤 원본 328개 파일 중 변경한 네 파일의 차이와 나머지 324개의 일치 여부를 출력합니다. 원본의 속성 생성기는 빌드 중 Python을 사용합니다.

## Blitz DOM 수정본

0.61.0부터 [blitz-dom 0.3.0-beta.8](https://github.com/DioxusLabs/blitz/tree/f3e1f422d83778d62e88aeb1641abe571bd9a7dd/packages/blitz-dom) 소스를 `vendor/blitz-dom`에 포함합니다. [MIT 라이선스](../paint/LICENSE-MIT)와 각 파일의 별도 고지를 따릅니다. 기본 스타일시트의 MPL 2.0 고지를 유지합니다.

- 원본의 `fetch_font_face_rules`는 스타일시트에서 찾은 모든 글꼴을 미리 요청합니다. `src/net.rs`에서 이 요청에 `Sec-Fetch-Dest: font`를 표시합니다. 브라우저의 `src/network.rs`는 글꼴 선택기가 있는 문서에서 이 표시를 읽고 중복 요청을 전송하지 않습니다. 페이지의 직접적인 Fetch API 호출과 이미지 요청은 이 경로를 거치지 않습니다.
- 0.67.0에서 `src/stylo/dom.rs`의 `:valid`, `:invalid` 판정을 DOM 요소의 유효성 상태와 연결했습니다.
- 0.68.0에서 `src/stylo/dom.rs`의 체크박스 상태를 `:indeterminate`와 연결했습니다. `assets/default.css`는 체크박스와 라디오 버튼에 기본 모양을 지정합니다. `paint/src/render/form_controls.rs`는 체크박스의 중간 상태를 가로선으로 표시하고 `appearance: none`이면 기본 모양을 그리지 않습니다.
- 0.69.0에서 `src/node/serialize.rs`가 HTML을 직렬화할 때 중첩된 template의 별도 문서 조각을 읽도록 수정했습니다. 빈 slot 등 종료 태그가 필요한 요소에는 종료 태그를 써서 다시 파싱할 때 형제 관계를 보존합니다.
- 0.70.0에서 `src/node/element.rs`에 호스트와 섀도 루트의 스타일 정보를 저장합니다. `src/stylo/dom.rs`는 선택자가 참조할 부모와 상속에 쓰는 부모를 구분합니다. `src/document.rs`는 분리된 템플릿의 스타일이 문서에 적용되지 않도록 하고, 창 크기가 바뀌면 섀도 루트의 미디어 조건을 다시 평가합니다.
- 0.72.0에서 `src/resolved_style.rs`는 `display: contents` 요소의 너비와 높이를 계산할 때 자체 상자가 없다는 점을 반영합니다. `src/node/node.rs`는 클릭한 위치가 부모의 overflow 경계 밖이면 그 안에서 잘린 자식을 선택하지 않습니다.
- 0.73.0에서 `src/document.rs`는 문서에 채택된 스타일시트를 별도 목록에 둡니다. 나중에 추가한 일반 시트도 이 목록 앞에 삽입합니다.
- 0.74.0에서 `src/stylo/traversal.rs`는 스타일시트나 속성이 바뀐 경우 애니메이션을 다시 평가하도록 Stylo에 알립니다. `src/document.rs`는 CSS 효과에 다음 프레임이 필요한지 창에 알려 줍니다.
- 0.75.0에서 `src/document.rs`가 요소에 적용된 전환과 애니메이션의 이름 및 재생 상태를 반환합니다. `src/stylo/animations.rs`는 음수 지연 시간의 절댓값을 `transitionrun`의 경과 시간에 반영합니다.
- 0.76.0에서 `src/document.rs`는 대상 요소와 효과 식별자를 확인한 뒤 재생 위치를 갱신합니다. 스크립트로 끝낸 전환은 재생을 위해 문서당 최대 256개를 보관하며 같은 속성에 새 전환이 있으면 복원하지 않습니다. `src/stylo/animations.rs`는 반복 경계를 넘을 때 Stylo의 일괄 계산을 사용합니다.
- 0.77.0에서 같은 조회 결과에 지연, 지속 시간, 반복 횟수, 채우기 방식, 재생 방향과 이징을 추가했습니다. CSS 애니메이션은 키프레임 단위로 이징을 적용하므로 효과 전체의 이징은 선형으로 표시합니다.
- 0.78.0에서는 `document.rs`의 `css_keyframes`가 효과 ID로 현재 적용된 CSS 규칙을 찾아 명시적 위치와 선언을 반환합니다.
- [원본 패키지](https://static.crates.io/crates/blitz-dom/blitz-dom-0.3.0-beta.8.crate)를 받아 `python3 upstream/check-vendor.py /path/to/blitz-dom-0.3.0-beta.8.crate`로 검사할 수 있습니다. SHA-256과 원본 75개 파일을 대조하고 수정한 파일 열 개의 차이를 출력합니다.

## 원본과의 대응

| 원본 파일 및 함수 | Rust 구현 | 확인한 범위 |
| --- | --- | --- |
| Blink core/fetch/fetch_manager.cc, body_stream_buffer.cc, place_holder_bytes_consumer.{cc,h}, platform/loader/fetch/bytes_consumer.{cc,h}, data_pipe_bytes_consumer.{cc,h}, buffering_bytes_consumer.{cc,h} | src/network/fetch.rs, src/script.rs, script/src/fetch/request/loader.rs, script/src/blob/streams/network.rs | 헤더와 본문 전달 분리, 읽기와 BYOB 대기 처리, 남은 바이트 소비 후 종료, 전송 실패 및 취소 전파. Mojo와 같은 청크 크기 및 버퍼링 시점은 보장하지 않음 |
| Blink core/fetch/body_stream_buffer.cc, form_data_bytes_consumer.cc, bytes_consumer_tee.cc, platform/loader/fetch/resource_fetcher.{cc,h} | script/src/blob/streams/body.rs, script/src/fetch/request/loader.rs, src/network.rs, src/script.rs | 메모리 기반 본문 읽기 및 독립 복제, 진행 중인 keepalive 요청의 64 KiB 한도. 스트림 전송과 문서 종료 후 전송은 미구현 |
| net/http/{http_response_headers,http_stream_parser,http_util}.cc, http_status_code_list.h, base/strings/escape.cc | src/network/redirect.rs | Fetch와 모듈 요청에 공통으로 적용하는 상태 코드 판정, 값이 다른 중복 Location 거부, 비ASCII 바이트 이스케이프 |
| Blink document_module_script_fetcher.cc, resource_response.cc, module_map.cc, module_import_meta.cc, net/url_request/redirect_info.cc, services/network/cors/cors_url_loader.cc | src/network/{module,cors}.rs, src/script.rs, script/src/modules.rs | 요청 URL과 모듈 유형별 캐시, 최종 URL을 기준으로 의존성 해석 및 오류 보고, URL 조각 상속, 단계별 CORS 검사와 출처 변경 |
| net/url_request/redirect_info.cc, redirect_util.cc, url_request.h | src/network/fetch.rs | 메서드와 요청 본문 유지 여부, 본문 헤더 삭제, 리디렉션 최대 20회. 각 단계에서 출처와 포트 재검사 |
| Blink core/frame/location.{cc,h,idl} | script/src/web_url.rs, script/src/main.rs | 문서 주소의 구성 요소와 문자열 변환. 읽기 전용이며 이동 및 재로드는 미구현 |
| Blink core/fetch/global_fetch.{cc,h}, fetch_manager.{cc,h}, net/base/data_url.cc, port_util.cc | script/src/fetch/request/loader.rs, script/src/fetch/response.rs, src/script.rs, src/network/fetch.rs | Window.fetch의 요청 생성, 취소와 Promise 처리, 동일 출처 검사와 리디렉션, 제한 포트, 불변 헤더 및 본문 전달. data: 디코딩은 data-url 크레이트 사용 |
| Blink core/fetch/request.{cc,h,idl}, request_init.idl, request_util.{cc,h}, fetch_request_data.{cc,h}, core/dom/abort_signal.cc | script/src/fetch/request.rs, fetch/mod.rs, blob/streams/body.rs, events/abort.rs | RequestInit 변환 순서, 상대 URL, 메서드, referrer, 캐시 옵션 검사, 본문 전달·복제, 종속 취소 신호. 실험적인 광고와 재시도 옵션은 미구현 |
| Blink platform/loader/cors/cors.cc, services/network/public/cpp/cors/cors.cc, net/http/http_util.cc | script/src/fetch/policy.rs, fetch/safelist.rs, fetch/headers.rs | 금지 헤더와 메서드 재정의, no-cors 헤더의 길이·문자·MIME 검사 |
| net/url_request/{url_request_job,referrer_policy,redirect_info}.cc, Blink platform/weborigin/security_policy.cc, core/{html/html_meta_element,execution_context/execution_context}.cc, services/network/cors/preflight_controller.cc | src/network/referrer.rs, src/network/{fetch,cors}.rs, src/blink/{loader,tree/stream}.rs, script/src/fetch/request/loader.rs | Fetch의 Referer 계산, 문서·요청 정책과 리디렉션별 정보 축소, 사전 요청에 적용 |
| services/network/cors/cors_url_loader.cc, services/network/public/cpp/{cors/cors,features}.cc, Blink platform/loader/fetch/resource_loader.cc | src/network/fetch.rs, src/network/cors.rs | CORS 플래그 유지, 출처 변경 시 Authorization 제거와 Origin 재계산, null 출처의 사전 요청 캐시 우회 |
| services/network/cors/cors_url_loader.cc, services/network/public/cpp/cross_origin_resource_policy.cc, Blink core/fetch/fetch_manager.cc, fetch_response_data.cc | src/network/cors/opaque.rs, src/network/fetch.rs, script/src/fetch/response.rs, script/src/fetch/request/loader.rs | no-cors 요청 헤더와 메서드 재검사, 리디렉션 시 출처 추적, Cross-Origin-Resource-Policy(CORP)와 opaque 응답 필터링 |
| services/network/cors/{preflight_cache,preflight_controller,preflight_result}.cc, Blink platform/exported/web_url_request.cc, base/strings/string_number_conversions_internal.h | src/network/cors/cache.rs, src/network/cors.rs, src/network.rs, script/src/fetch/request/loader.rs | 사전 요청의 유효 기간과 저장 한도, 자격 증명·메서드·헤더 재검사, Request.cache에 따른 읽기·쓰기 제어 |
| services/network/public/cpp/cors/cors.cc, services/network/cors/{cors_url_loader,preflight_controller,preflight_result}.cc | src/network/cors.rs, src/network/fetch.rs, script/src/fetch/request/loader.rs, script/src/fetch/response.rs | CORS 요청의 Origin, OPTIONS와 허용 메서드·헤더 확인, 자격 증명 모드별 출처 검사, 스크립트에 공개할 응답 헤더와 Response.type |
| Blink core/fetch/response.{cc,h,idl}, response_init.idl, fetch_response_data.{cc,h}, body.{cc,h,idl}, body_stream_buffer.{cc,h}, readable_stream_bytes_consumer.cc, fetch_data_loader.cc | script/src/fetch/response.rs, fetch/headers.rs, blob/streams/body.rs, reader.rs, tee.rs, pipe.rs, codec.rs | 문서 내 Response 생성, 상태와 헤더 변경 제한, redirect·error·json, 본문 잠금과 읽기·취소, 복제 시 두 번째 스트림의 청크 복사, 본문 소비와 textStream. 서비스 워커 및 중지된 문서의 작업 스케줄링 미구현 |
| Blink core/html/forms/form_data.cc, platform/network/form_data_encoder.cc | script/src/web_url/params/body.rs | URL 인코딩과 multipart 본문, 중복 필드, 인메모리 파일의 바이트, 이름과 유형. multipart 파서는 표준 CRLF 경계와 기본 매개변수를 처리하며 모든 MIME 문법과 오류 복구를 검증하지 않음 |
| Blink core/fetch/headers.{cc,h,idl}, fetch_header_list.{cc,h}, platform/loader/fetch/fetch_utils.cc, platform/network/http_parsers.cc, net/http/http_util.{cc,h} | script/src/fetch/headers.rs, fetch/mod.rs, sequence.rs, pair_iterable.rs | 생성자와 ByteString 변환, 이름과 값 검사, 공백 제거, 중복 결합과 Set-Cookie, 수정 중 정렬 순회. 요청·응답 헤더 변경 제한 |
| V8 wasm/wasm-js.cc, wasm/wasm-limits.h, wasm/wasm-objects.cc, wasm/wasm-constants.h, objects/backing-store.cc, builtins/builtins-arraybuffer.cc | script/src/wasm_memory.rs, script/boa_engine/src/builtins/array_buffer/{mod,shared}.rs | Memory 생성, i32·i64 주소 단위 변환, 페이지 확장, 일반 버퍼의 분리 키, 고정·가변 버퍼 간 전환, 공유 버퍼의 길이·별칭 유지와 페이지 단위 확장 |
| Blink bindings/core/v8/native_value_traits_impl.{cc,h}, native_value_traits_buffer_sources.cc, platform/bindings/exception_messages.cc | script/src/blob/{data,decoder,encoder}.rs | 공유·가변 버퍼와 뷰를 넘겼을 때 인코딩 API의 예외 처리. Blob과 바이트 스트림에서도 가변 버퍼 거부 |
| Blink html_parser_idioms.cc, html_meta_charset_parser.cc | src/blink/meta.rs | ExtractCharset, 메타 속성 우선순위, head와 최초 1024바이트 검사, 원시 텍스트 제외 |
| Blink text_resource_decoder.cc | src/blink/decoder.rs | BOM, HTTP charset, UTF-16 서명, 메타 선언 및 XML 선언 판정. 전체 버퍼를 한 번에 처리 |
| Blink document.cc | src/blink/mod.rs, script/src/main.rs | CanonicalizedTitle, SetReadyState와 FinishedParsing의 이벤트 일부 |
| Blink dom/mutation_observer.cc, mutation_observer_registration.cc, mutation_observer_interest_group.cc, mutation_record.cc, child_list_mutation_scope.cc | script/src/events/dom/mutations.rs, edit.rs | 등록 옵션, 전달 대상 병합, 이전 값 보존, 분리된 하위 트리의 임시 등록, 마이크로태스크 단위 배달 및 생성 순서 |
| Blink dom/range.cc, range_boundary_point.h, abstract_range.cc, text.cc | script/src/events/dom/range.rs, edit.rs | 텍스트 분할과 병합, 경계점 보정, 선택 영역 복제·추출·삭제·삽입 및 감싸기 일부 |
| Blink dom/dom_token_list.{cc,idl}, space_split_string.cc, class_collection.{cc,h}, html/parser/html_parser_idioms.h | script/src/events/dom/{tokens,lists,mod,parser,bridge}.rs, src/blink/{tree/stream,loader}.rs, src/script.rs | classList의 인덱스와 순회, 순서를 보존한 중복 제거와 교체, 문서 모드별 getElementsByClassName 조회 |
| Blink dom/attr.cc, named_node_map.cc, attribute_collection.h, element.cc, css/selector_query.cc | script/src/events/dom/attributes.rs, mod.rs | Attr 노드 생성과 연결·분리, NamedNodeMap의 순서와 이름 조회, 네임스페이스별 변경 알림, ID와 속성 및 하위 요소 조회 일부 |
| Blink dom/element.cc, html/html_template_element.cc, xml/dom_parser.cc | script/src/events/dom/parser.rs, bridge.rs, src/script.rs | SetInnerHTMLInternal과 SetOuterHTMLInternal의 교체 경로, template.content 및 분리 문서 생성 일부. HTML은 html5ever, XML은 roxmltree 사용 |
| Blink dom/container_node.cc, node.cc, child_node.idl, parent_node.idl | script/src/events/dom/edit.rs | EnsurePreInsertionValidity, CollectChildrenAndRemoveFromOldParent, InsertBefore, ReplaceChild, RemoveChild, AppendChild의 일부 동작과 형제 기준 삽입 |
| Blink dom/node.cc, element.cc, character_data.cc, document_fragment.cc | script/src/events/dom/mod.rs, bridge.rs, src/script/tree.rs | 텍스트와 속성, 부모와 형제 탐색, 조각 삽입, 복제, 렌더러와 요소 번호 공유 |
| Blink dom/child_node_list.cc, static_node_list.h, html/html_collection.{cc,idl} | script/src/events/dom/{indexed,lists,tokens}.rs | 인덱스와 item, namedItem, id 우선 조회, 이름이 있는 속성의 열거 순서와 쓰기 제한, 순회, 실시간 목록과 고정된 조회 결과 |
| Blink dom/tag_collection.{cc,h}, html/html_tag_collection.{cc,h} | script/src/events/dom/{lists,mod,parser,bridge}.rs, src/script.rs, src/script/tree.rs | getElementsByTagName, getElementsByTagNameNS, HTML과 XML의 이름 비교, 네임스페이스와 접두사 보존 |
| Blink dom/events/event.cc, custom_event.cc 및 관련 IDL | script/src/events/event.rs | 생성자, initEvent와 initCustomEvent, 취소 및 전파 플래그, 시간, 이벤트 경로와 전달 도중의 재초기화 제한 |
| Blink dom/events/event_target.cc, event_listener_map.cc, registered_event_listener.cc | script/src/events/mod.rs | 등록과 제거, 중복 판정, 리스너 목록 복사, capture, once, passive, 객체형 handleEvent, 속성 핸들러와 예외 전달 |
| Blink dom/events/event_dispatcher.cc, event_path.cc | script/src/events/mod.rs, bindings.rs, src/script.rs, src/engine.rs | 문서와 창을 포함한 경로, 캡처와 버블링 단계, 전달 종료 정리, 사용자 클릭의 기본 동작 취소 |
| Blink dom/abort_controller.cc, abort_signal.cc 및 관련 IDL | script/src/events/abort.rs | abort, reason, throwIfAborted, 리스너 제거와 abort 이벤트 순서, 약한 참조를 통한 취소 처리 |
| Blink script_loader.cc, mime_util.cc, allowed_by_nosniff.cc | src/blink/classic.rs, src/blink/loader.rs, src/network.rs | 일반 스크립트의 type, language, nomodule, for/event 판정 및 응답 MIME 처리 |
| Blink html_document_parser.cc, html_parser_script_runner.cc, html_tree_builder.cc, html_construction_site.cc | src/blink/tree/stream.rs, src/engine.rs, src/blink/loader.rs | PumpTokenizer, RunScriptsForPausedTreeBuilder의 중단과 재개, 실행 전 마이크로태스크, defer·DOMContentLoaded 순서 일부. 토큰 생성과 열린 요소 스택은 html5ever 사용 |
| Blink html_script_element.cc, script_loader.cc, pending_script.cc, document.cc | script/src/events/dom/scripts.rs, bridge.rs, src/script.rs | PrepareScript의 빈 내용과 실행 이력 확인, 연결된 인라인 일반 스크립트 실행, currentScript 복원, 파서 삽입 기록 |
| Blink module_pending_script.cc, module_script.cc, script_runner.cc, script_loader.cc | src/blink/loader.rs, script/src/main.rs, script/src/events/dom/scripts.rs, script/src/timers/mod.rs | GetScriptSchedulingTypePerSpec의 모듈 처리, 파서 스크립트의 지연 실행, 동적 삽입을 실행 대기열에서 처리 |
| Blink parsed_specifier.cc, modulator_impl_base.cc, module_import_meta.cc, dynamic_module_resolver.cc | script/src/modules.rs | URL과 상대 경로 해석, 매핑되지 않은 이름 거부, 정적·동적 import 및 import.meta의 URL과 resolve |
| Blink script/import_map.cc, pending_import_map.cc, document_modulator_impl.cc | script/src/modules/import_map.rs, script/src/modules.rs, script/src/modules/graph.rs | JSON 구조 검사, URL 정규화, 범위별 최장 일치, 경로 이탈 차단, 여러 맵 병합과 이미 해석한 이름 보호 |
| Blink script_loader.cc, document.cc의 ProcessBaseElement | src/blink/loader.rs, src/blink/base.rs, script/src/events/dom/scripts.rs | 인라인 모듈 준비와 평가 분리, 삽입 시점에 맵 등록, 문서에서 첫 번째 base[href]의 주소 사용 |
| Blink core/url/url.cc, url.idl, url_utils.cc, url_utils_read_only.cc | script/src/web_url.rs | URL 생성, parse, canParse, 문자열 변환, origin 및 주소 구성 요소. 실제 파싱과 변경은 rust-url 사용 |
| Blink core/url/url_search_params.cc, url_search_params.idl, url.cc, url_utils.cc, platform/weborigin/kurl.cc, url/url_canon_pathurl.cc | script/src/web_url.rs, script/src/web_url/{params,init}.rs | 주소에 연결된 목록과 독립 목록, 문자열 및 순회 가능한 입력과 레코드 변환, 중복 처리, UTF-16 순서의 안정 정렬, 변경이 반영되는 반복자 |
| Blink platform/network/form_data_encoder.cc, core/html/forms/form_data.cc | script/src/web_url/{form,params}.rs | 문자열과 파일 항목, 파일명 지정에 따른 복제, UTF-8 쿼리 해석, 개행을 보존하는 폼 인코딩 |
| Blink core/fileapi/blob.cc의 stream과 textStream, core/fetch/body_stream_buffer.cc, blob_bytes_consumer.cc, core/streams/text_decoder_transformer.cc | script/src/blob/streams/mod.rs | 메모리의 Blob을 읽기 요청에 따라 비동기로 분할하고 UTF-8 디코더 상태를 유지. 저장소와 작업 스케줄링은 자체 구현 |
| Blink core/streams/pipe_to_engine.cc, pipe_options.cc, readable_stream.cc, stream_pipe_options.idl | script/src/blob/streams/pipe.rs, reader.rs, script/src/events/abort.rs | pipeTo와 pipeThrough의 초기 상태 검사, 신호 등록과 제거, 쓰기 용량에 맞춘 읽기, 닫기·에러·취소 전파 및 잠금 해제 |
| Blink modules/encoding/text_encoder_stream.cc와 text_decoder_stream.cc, core/streams/text_decoder_transformer.cc | script/src/blob/streams/codec.rs, script/src/blob/decoder.rs | UTF-16 서로게이트 쌍의 분할, 미완성 입력과 종료 처리, encoding_rs를 통한 증분 디코딩, BOM 및 오류 처리 |
| Blink core/streams/transform_stream.cc, transform_stream_default_controller.cc | script/src/blob/streams/transform.rs | 시작 Promise 공유, 읽기 대기열이 가득 찼을 때 쓰기 대기, transform과 flush, 오류 및 종료 전파. transformer.cancel은 WPT에 맞게 추가 |
| Blink core/streams/writable_stream.cc, writable_stream_default_controller.cc, writable_stream_default_writer.cc | script/src/blob/streams/{writable,deferred}.rs, script/src/events/abort.rs | 쓰기 순서와 잠금, 대기열 크기 및 ready 교체, 비동기 시작과 종료, 처리 중인 요청 및 취소 신호와 오류 전파 |
| Blink core/streams/readable_stream.cc, readable_stream_default_controller.cc, readable_stream_default_reader.cc, readable_stream_generic_reader.cc, queue_with_sizes.cc, 두 queuing_strategy 구현 | script/src/blob/streams/{mod,reader,strategy}.rs | 잠금과 해제, 시작 및 읽기 순서, 대기열 크기와 추가 읽기 조건, 종료와 취소, 오류 전파 |
| Blink core/streams/readable_byte_stream_controller.cc, readable_stream_byob_reader.cc, readable_stream_byob_request.cc | script/src/blob/streams/bytes.rs | 버퍼 이전, 최소 읽기 단위, 정렬과 나머지, respond와 respondWithNewView, 자동 할당 |
| Blink core/streams/readable_stream.cc의 IterationSource, tee_engine.cc, byte_stream_tee_engine.cc | script/src/blob/streams/{iteration,tee}.rs | 비동기 반복과 중단, 두 분기의 읽기와 취소, 바이트 복제 |
| Blink core/fileapi/blob.cc, file.cc, platform/blob/blob_data.cc, platform/wtf/text/line_ending.cc | script/src/blob/{mod,data}.rs, script/src/sequence.rs | BlobPart 변환, 생성 시점의 바이트 복사, Linux 개행 처리, MIME 유형 정규화, 바이트 범위 계산, 수정 시각과 읽기 |
| Blink core/fileapi/file_reader.cc, file_reader_data.cc, core/events/progress_event.cc | script/src/events/{reader,payload}.rs, script/src/timers/mod.rs | 읽기 상태 전환, 중단과 재진입, 진행 이벤트, 바이트 버퍼 및 바이너리 문자열, 텍스트와 데이터 URL 변환 |
| Blink modules/encoding/text_encoder.cc, text_decoder.cc | script/src/blob/{encoder,decoder}.rs | UTF-16 단위 수와 UTF-8 바이트 수, 분할 입력과 오류 처리, BOM 옵션. 라벨 표와 코덱은 encoding_rs 사용 |
| Blink core/messaging/message_channel.cc, message_port.cc, core/events/message_event.cc, bindings/core/v8/serialization/post_message_helper.cc, v8_script_value_serializer.cc, v8_script_value_deserializer.cc, serialized_script_value.cc, V8 src/objects/value-serializer.cc | script/src/events/messaging/{mod,clone}.rs, script/src/events/payload.rs | 두 포트 연결, 전송 목록 확인, 큐 이전, 객체 그래프, 가변 버퍼와 뷰 복사. V8의 WriteJSMap, WriteJSSet, WriteJSError에 따른 순서와 순환 참조 처리. 문서 안에서 Rust 객체로 전달 |
| Blink core/dom/{element,node,shadow_root,tree_scope,tree_scope_adopter,slot_assignment}, core/html/html_slot_element | script/src/events/dom/{shadow,slots,edit,bridge,mod}.rs | 루트 생성, 트리별 검색, 복제와 문서 이동, 이름과 수동 배정, 대체 콘텐츠 |
| Blink core/dom/events/{event_path,event_dispatcher}, core/dom/mutation_observer | script/src/events/{mod,event,payload,dom/mutations}.rs | 이벤트 대상과 경로 조정, 닫힌 루트 필터링, slotchange 전달 |
| Blink core/css/{style_sheet_list,style_sheet,css_style_sheet}, core/html/html_style_element | script/src/events/dom/sheets.rs | 연결된 인라인 스타일시트 목록과 소유 노드 |
| Blink core/html/forms/{form_data,form_data_event,submit_event,html_form_element,html_select_element,html_button_element,input_type,base_checkable_input_type,hidden_input_type,submit_input_type,image_input_type}, core/loader/form_submission | script/src/events/dom/validity/{submission,checkable}.rs, script/src/web_url/params/body.rs, script/src/main.rs, src/{engine,script}.rs | 폼의 항목 순서, 제출 버튼, 체크 상태, 이벤트 취소와 GET 탐색 |
| Blink core/html/forms/{listed_element,validity_state,html_form_element,html_form_control_element,html_field_set_element,html_button_element,html_output_element}, core/html/html_object_element | script/src/events/dom/{validity,select,lists,bridge}.rs, src/script/tree.rs | 검사 대상, 첫 legend 예외, 폼 소유자와 목록, 사용자 지정 오류, invalid 및 submit 이벤트, CSS 상태 |
| Blink core/html/forms/{html_input_element,html_text_area_element,text_control_element,input_type,step_range}, 각 입력 유형의 ValueMissing, TypeMismatch, PatternMismatch, ParseToNumber | script/src/events/dom/validity.rs, script/src/events/dom/validity/limits.rs | 필수 값과 라디오 그룹, 이메일과 URL, 패턴, 날짜·시간·숫자 범위와 간격 |
| Blink core/html/forms/{html_select_element,html_option_element,html_opt_group_element,html_options_collection,option_list} | script/src/events/dom/{select,lists,indexed,edit,attributes,bridge,parser}.rs, src/script/tree.rs | 옵션 순회, 선택과 기본값, HTML 파싱과 DOM 변경, 폼 초기화와 :checked 갱신 |
| Blink core/execution_context/navigator_base.cc, core/html/html_body_element.idl, core/html/forms/html_select_element.idl, html_option_element.idl | script/src/main.rs, script/src/events/dom/{mod,lists,attributes}.rs | 축소된 Linux 플랫폼 문자열, body와 option 객체 이름, select의 옵션 순회와 컬렉션의 length 재정의 |
| Blink core/dom/dom_exception.cc, dom_exception.idl, bindings/core/v8/v8_throw_dom_exception.cc, platform/bindings/exception_messages.cc, V8 src/builtins/builtins-error.cc | script/src/events/exception.rs | DOMException 이름과 코드, 25개 상수, DOM API 오류의 스택 기록, Error.isError의 내장 오류와 DOM 예외 구별 |
| Blink platform/loader/subresource_integrity.cc | src/blink/integrity.rs, src/network.rs | 해시 알고리즘 선택, 표준 및 URL용 Base64 처리, 내용 디코딩 전 가장 강한 알고리즘의 해시 중 하나와 일치하는지 확인 |
| Blink module_map.cc, module_record_resolver_impl.cc, module_tree_linker.cc | script/src/modules.rs | 문서별 URL과 모듈 유형에 따라 레코드 재사용, 반복·순환 참조, 구문 오류 객체 보존. 최종 연결과 평가는 Boa의 Module로 실행 |
| Blink module_tree_linker.cc의 FindFirstParseError | script/src/modules/graph.rs | 진입점별 깊이 우선 탐색, 구문 오류 객체 공유, 파일 요청 실패 우선 처리 |
| V8 src/objects/source-text-module.cc의 FinishInstantiate, ResolveExport, ResolveExportUsingStarExports 및 src/common/message-template.h | script/src/modules/graph.rs | 의존 모듈부터 이름 확인, 별칭 추적, 순환 참조와 이름 누락 및 충돌 진단. V8의 셀은 모듈과 지역 이름 쌍으로 표현 |
| Blink cross_origin_attribute.cc, html_script_element.idl, script_loader.cc, fetch_parameters.cc, module_script_loader.cc, module_tree_linker.cc, dynamic_module_resolver.cc, window.idl | src/network/script.rs, src/network/cors.rs, src/blink/loader.rs, src/script.rs, script/src/{main,modules,modules/graph,events/dom/mod,events/dom/scripts}.rs | 모듈별 자격 증명 모드, 문서 출처에 대한 CORS 검사, 상위 모듈 URL과 응답 정책 상속, crossOrigin·referrerPolicy 속성 및 window.origin |
| V8 api.cc의 Message::IsSharedCrossOrigin과 isolate.cc의 ComputeLocation, Blink classic_script.cc와 v8_initializer.cc | script/boa_engine/src/{script,error/mod,vm/source_info/mod,builtins/eval/mod,builtins/function/mod}.rs, script/src/events/{dom/scripts,reporting}.rs | 컴파일한 코드의 출처 및 줄 오프셋 보존, 예외 발생 프레임의 위치와 오류 공개 여부 확인 |
| Blink ImageBitmapFactories, image_bitmap.cc의 ParseDstSize와 ParseOptions, image_bitmap_source.cc | script/src/events/bitmap/{mod,pixels}.rs | 부호 있는 자르기 영역 정규화, 빈 픽셀 채우기, 비율에 맞춘 크기 계산, 수직 반전, 비동기 생성과 close |
| Blink ImageBitmapRenderingContext::SetImage, transferFromImageBitmap, GetImageAndResetInternal | script/src/events/dom/canvas/{renderer,offscreen}.rs, script/src/events/dom/canvas.rs | 컨텍스트 선택, 입력 비트맵 분리, 투명 버퍼 복원, 오프스크린 전송과 화면 갱신 |
| Blink HTMLImageElement, ImageLoader::Decode와 RejectPendingDecodes | script/src/events/dom/pictures.rs, script/src/fetch/request/loader.rs, src/{network,script}.rs, src/blink/images.rs | 이미지 생성, 크기, 디코딩과 이벤트, 원본 교체 시 이전 작업 취소, 같은 출처의 이미지 재사용과 Canvas 연동 |
| Blink HTMLCanvasElement::ToDataURLInternal, CanvasAsyncBlobCreator, ImageEncoderUtils, ImageEncoder::ComputeJpegQuality, ImageDataBuffer | script/src/events/dom/canvas/encode.rs, script/src/blob/mod.rs | MIME 선택, JPEG 품질과 투명도, 호출 시점의 픽셀 복사, 비동기 Blob 콜백과 Promise |
| Blink OffscreenCanvas, OffscreenCanvasModule, HTMLCanvasElementModule, OffscreenCanvasRenderingContext2D, V8ScriptValueSerializer | script/src/events/dom/canvas/{offscreen,paint}.rs, script/src/events/dom/canvas.rs, script/src/events/messaging/clone.rs | 2D 컨텍스트, 불투명 버퍼, 크기 변경, 비트맵 소유권 이전, 원래 요소에 표시, 전송 목록 검사와 분리 |
| Blink WindowProperties::AnonymousNamedGetter, WindowNameCollection::ElementMatches | script/src/events/dom/{lists,bridge}.rs | 현재 문서의 id 및 form, img, embed, object의 name으로 창에서 요소를 조회하고 여러 요소가 일치할 때 실시간 HTMLCollection 반환 |
| Blink Canvas2DRecorderContext::drawImage, CanvasRenderingContext::AdjustRectForCanvas, ClipRectsToImageRect, gfx::RectF | script/src/events/dom/canvas/draw.rs | 인자 변환 후 원본 복사, 음수 크기 정규화, 원본과 출력 사각형의 비례 자르기, 픽셀 샘플링 |
| Blink core/css/parser/css_supports_parser.{cc,h}, css_parser.cc의 ParseSupportsCondition, css_parser_impl.cc의 ConsumeImportRule, dom_window_css.cc와 css_markup.cc의 SerializeIdentifier | src/blink/supports.rs, media/src/sheets.rs, src/script.rs, script/src/css.rs | 조건식과 선언의 구분, 논리 연산과 잘못된 구문, CSS.supports 두 호출 형식, CSS.escape의 UTF-16 식별자 직렬화, 조건부 문서 글꼴 |
| Blink core/css/rule_set.cc의 AddRulesFromSheet, style_rule_import.cc의 RequestStyleSheet와 IsLoading, style_sheet_contents.cc의 IsLoading과 CheckLoaded | media/src/sheets.rs, src/network/sheets.rs, src/network.rs, src/engine.rs, script/src/events/dom/fonts/set.rs | 가져온 스타일시트의 순서, 조건, 조상 URL을 통한 순환 차단, 가져오기 완료에 따른 스크립트 재개와 글꼴 연결 |
| Blink core/loader/resource/css_style_sheet_resource.cc의 CanUseSheet, core/dom/document.h의 IsScriptExecutionReady, core/script/html_parser_script_runner.cc | src/network/sheets.rs, src/network.rs, src/blink/loader.rs, src/engine.rs | HTTP 스타일시트의 MIME 검사, 렌더링을 차단하는 CSS와 파서 스크립트의 순서 |
| Blink core/css/font_face_cache.cc의 Add, Remove, ClearCSSConnected | script/src/events/dom/fonts/set.rs, script/src/events/dom/fonts/layout.rs, src/script.rs | 연결된 스타일시트의 글꼴을 DOM 순서로 합치고 바뀌지 않은 규칙의 글꼴 객체 유지 |
| Blink core/css/css_font_selector.{cc,h}의 FontFaceInvalidated와 DispatchInvalidationCallbacks, style_engine.{cc,h}의 MarkFontsNeedUpdate와 InvalidateStyleAndLayoutForFontUpdates | script/src/events/dom/fonts/layout.rs, src/script/fonts.rs, src/script.rs, src/engine.rs | 글꼴 집합 변경을 문서에 전달하고 다음 레이아웃에서 스타일과 줄바꿈 갱신. 개별 요소별 최적화와 글꼴 캐시 전체는 미구현 |
| Blink platform/fonts/web_font_typeface_factory.cc, Skia SkFontArguments.h, OTS src/ots.cc의 ProcessTTC와 ProcessTTF | script/src/events/dom/fonts/collection.rs | TTC 1·2의 절대 위치, 글꼴별 테이블 범위와 공유 검사, 기본 인덱스 0의 독립 sfnt 작성 |
| third_party/woff2/src/woff2_dec.cc의 ReadWOFF2Header, WriteHeaders, ReconstructFont | script/src/events/dom/fonts/woff2/collection.rs | 컬렉션 인덱스 해석과 정렬, 공유 테이블의 위치와 체크섬 복원 |
| Blink WebFontDecoder::DecodeFontWithIft, third_party/woff2/src/woff2_dec.cc의 ReadWOFF2Header, ReadTableDirectory, ReconstructFont, ReconstructTransformedHmtx | script/src/events/dom/fonts/woff2/mod.rs, fonts/sfnt.rs | 단일 글꼴의 테이블 목록, 블록 크기, 가로 쓰기 폭과 왼쪽 여백, sfnt 디렉터리와 체크섬 |
| third_party/woff2/src/variable_length.cc, table_tags.cc, woff2_dec.cc의 ReconstructGlyf, TripletDecode, StorePoints, StoreLoca | script/src/events/dom/fonts/woff2/{mod,glyph}.rs | 가변 길이 정수, 태그 63개, 단순·복합 글리프, 경계 상자와 위치 테이블 |
| Blink WebFontDecoder, OTS src/ots.cc의 ValidateVersionTag, ProcessWOFF, ProcessGeneric, GetTableData | script/src/events/dom/fonts/{woff,sfnt}.rs | WOFF 1 크기, 정렬, 블록 위치, 압축 해제 및 sfnt 재구성. 개별 테이블 검증과 재작성은 제외 |
| Blink core/css/properties/css_parsing_utils.cc의 IsSupportedKeywordTech 및 IsSupportedKeywordFormat, parser/at_rule_descriptor_parser.cc의 IsSupportedFontFormat과 ConsumeFontFaceSrcURI | font-support/src/lib.rs, src/blink/supports.rs, script/src/events/dom/fonts/css.rs, vendor/stylo | 글꼴 조건을 공유하고 `format()` 다음의 `tech()` 목록과 잘못된 후보 건너뛰기를 처리. Rust에서 사용할 수 있는 형식과 기술만 허용 |
| Blink AtRuleDescriptorParser의 ConsumeFontFaceSrc, CSSFontFaceSrcValue::IsSupportedFormat | script/src/events/dom/fonts/css.rs | format() 힌트, 잘못된 후보 건너뛰기, 형식 힌트 없는 .eot 제외 |
| Blink FontFace, CSSFontFace, BinaryDataFontFaceSource, RemoteFontFaceSource | script/src/events/dom/fonts/{mod,css}.rs, script/src/fetch/request/loader.rs | 글꼴 설명자, 바이너리 복사, 여러 URL 순차 시도, 로딩 상태와 실패 원인 |
| Blink FontFaceSet, FontFaceSetDocument, FontFaceSetLoadEvent | script/src/events/dom/fonts/{set,layout}.rs, script/src/events/{dom/bridge,payload}.rs, src/script.rs | CSS 규칙과 스크립트가 등록한 글꼴, 집합 순회, 레이아웃 갱신 전후의 ready 판정과 이벤트 |
| Blink FontSelectionValue, FontSelectionAlgorithm, FontFace::GetFontSelectionCapabilities, FontFaceCache::FontSelectionQueryResult::GetOrCreate | script/src/events/dom/fonts/{selection,mod,css,layout}.rs, script/src/events/dom/canvas/text/style.rs, src/script/fonts.rs | 너비, 기울기, 굵기의 범위와 우선순위, 문자별 후보 선택과 문서의 계산된 스타일 전달 |
| Blink CSSSegmentedFontFace, OpenTypeBaselineMetrics | script/src/events/dom/fonts/mod.rs, script/src/events/dom/canvas/text/layout.rs | 문자 범위, 가로쓰기 BASE 테이블, 글꼴별 크기와 높이 조정 |
| Blink BaseRenderingContext2D::font, DrawTextInternal, CanvasRenderingContext2DState | script/src/events/dom/canvas/text/{mod,style}.rs | 글꼴 문자열 해석 및 직렬화, 자간·어간, 정렬과 너비 제한, 상태 저장 및 복원 |
| Blink PlainTextNode, PlainTextPainter, ShapeResult, SimpleFontData::TrySetNormalizedTypoAscentAndDescent, TextMetrics::Update | script/src/events/dom/canvas/text/{layout,mod}.rs, canvas/path/raster.rs | 양방향 순서와 글리프 배치, 윤곽을 경로로 변환, 글꼴 높이 정규화, 기준선과 잉크 경계, 가장자리 처리 |
| Blink CanvasPath, Path2D, DOMPointInit | script/src/events/dom/canvas/path/{bindings,curves}.rs | 경로 복사와 추가, 2차·3차 베지어, 타원, 둥근 사각형, 입력 변환과 예외 순서 |
| Skia SkPathBuilder::arcTo, SkPoint::setLength, Blink FloatRoundedRect::ConstrainRadii | script/src/events/dom/canvas/path/curves.rs | 두 접점과 원뿔 곡선의 가중치, 반지름이 겹칠 때 공통 축소 비율 계산 |
| Blink Canvas2DRecorderContext::stroke, IsPointInPathInternal, IsPointInStrokeInternal, StrokeData | script/src/events/dom/canvas/{path,paint}.rs, canvas/path/raster.rs | 사용자 좌표에서 점선과 외곽선 계산, 경로의 비영·홀짝 규칙, 클리핑과 점 포함 판정 |
| Blink Canvas2DRecorderContext::createPattern, CanvasPattern, ImagePattern::CreateShader | script/src/events/dom/canvas/pattern.rs, canvas/draw.rs, canvas/gradient/mod.rs | 원본 스냅샷, 양방향·단방향 반복과 반복 해제, 변환 후 경계의 알파 보간 |
| Blink DOMMatrixReadOnly::ValidateAndFixup2D, SetDictionaryMembers, CanvasPattern::setTransform | script/src/events/dom/canvas/matrix.rs, canvas.rs | 2차원 행렬의 기본값과 속성 별칭 검사, 이동·회전·크기 변경, 좌표 역변환 |
| Blink CanvasPath::arc, CanonicalizeAngle, AdjustEndAngle | script/src/events/dom/canvas/path.rs | 원호 각도 정규화, 호의 방향과 연결선 |
| Blink Document::createElementNS, ImageLoader와 CanvasImageSource | script/src/events/dom/mod.rs, src/blink/images.rs, src/script.rs | 이름 공간이 있는 요소 생성 일부, 디코딩 실패와 아직 불러오지 않은 이미지 구분 |
| Blink CanvasGradient, CanvasStyle, Gradient::SortStopsIfNecessary, Color::GetColorInterpolationSpace | script/src/events/dom/canvas/gradient/{mod,colors}.rs, canvas/paint.rs | 색상 위치 검증, 안정 정렬, 양 끝 색 연장, 알파를 곱하기 전 보간, 변경된 그라디언트 재사용 |
| Blink Canvas2DRecorderContext::createLinearGradient, createRadialGradient, createConicGradient, Skia SkRasterPipeline_opts.h와 SkConicalGradient | script/src/events/dom/canvas/gradient/geometry.rs, canvas/path.rs | 그릴 때의 좌표 변환, 선형 투영, 원 두 개로 정한 방사형 영역, 회전각과 원뿔형 각도 계산 |
| Blink CanvasRenderingContext2DState, CanvasPath, AffineTransform, blend_mode.cc | script/src/events/dom/canvas.rs, canvas/{paint,path}.rs | 행렬과 그리기 상태, 전역 투명도, 합성 연산, 직선 경로의 nonzero·evenodd 채우기와 클리핑 |
| Blink ImageData::ValidateAndCreate, HTMLCanvasElement, BaseRenderingContext2D | script/src/events/bitmap/data.rs, script/src/events/dom/{canvas,bridge,mod}.rs, src/script/tree.rs | RGBA 배열의 종류·크기 검증, 캔버스 크기 초기화, 읽기와 쓰기, 변경한 픽셀을 렌더러로 전달 |
| Blink UniversalGlobalScope::atob 및 btoa, platform/wtf/text/base64.cc | script/src/events/binary_strings.rs | Latin-1 변환, ASCII 공백과 패딩 처리, 유효하지 않은 입력에 InvalidCharacterError 발생 |
| Blink rejected_promises.cc의 ProcessQueue, ProcessQueueNow, HandlerAdded와 promise_rejection_event.cc 및 IDL | script/src/events/{rejections,payload,bindings}.rs, script/src/timers/mod.rs, script/boa_engine/src/{builtins/promise/mod,object/builtins/jspromise}.rs | 처리기 등록 시점에 따른 통지와 취소, 오류 비공개 처리, 약한 참조, 1,000건 초과 시 가장 오래된 100건 제거 |
| Blink html_details_element.cc의 ParseAttribute, toggle_event.cc와 IDL, js_event_handler_for_content_attribute.cc의 GetListenerObject | script/src/events/{mod,dom/mod,dom/bridge,payload}.rs | open 속성 반영, 연속 변경 시 작업 취소와 재등록, 인라인 처리기를 처음 참조할 때 컴파일 |
| Blink universal_global_scope.cc, v8_script_runner.cc, execution_context.cc, error_event.cc, error_event.idl, error_event_init.idl, js_event_handler.cc, scheduled_action.cc | script/src/events/{bindings,mod,payload,reporting}.rs, script/src/timers/mod.rs | reportError, ErrorEvent 생성, 창의 onerror에 인수 5개 전달, 중복 보고 방지, 문자열 타이머의 오류 처리 |
| Blink classic_script.cc, script_fetch_options.cc, referrer_script_info.cc, error_event.cc | src/network/script.rs, src/blink/loader.rs, script/src/{modules,events/mod,events/dom/scripts}.rs, script/boa_engine/src/script.rs | 일반 스크립트의 CORS 모드, 리디렉션과 참조 정책, 오류에 표시할 최초 주소와 동적 import에 사용할 최종 주소 분리, 직접 실행 오류 정보 제한 |
| Blink selector_query.cc의 SelectorQueryCache::Add | script/src/events/dom/mod.rs | DOM 순회 전에 선택자 목록의 빈 항목과 일부 잘못된 클래스 및 의사 선택자 구문을 검사 |
| Blink module_script_fetcher.cc, document_module_script_fetcher.cc, module_script_loader.cc | src/network.rs, src/blink/loader.rs, src/script.rs, src/engine.rs | HTTP 성공 상태와 JS·JSON MIME 확인, UTF-8 디코딩, 요청 중 문서별 실행 일시 정지. 출처와 응답 검사는 Rust 호스트에서 시행 |
| Blink pending_script.cc, document.cc | script/src/modules.rs, script/src/events/mod.rs, src/blink/tree/stream.rs | 네트워크 실패와 실행 예외의 이벤트 대상 구분, 파서가 기록한 인라인 스크립트 시작 줄 전달 |
| Blink scheduler/dom_timer.cc, scheduler/scheduled_action.cc, common/features.cc | script/src/timers/mod.rs | DOMTimerCoordinator의 문서별 ID 발급과 취소, 중첩 단계, 기본 0ms 반복, 함수와 문자열 콜백 |
| Blink platform/timer.cc 및 .h | script/src/timers/mod.rs | TimerBase::RunInternal의 누락된 주기 건너뛰기와 AugmentRepeatInterval의 다음 실행 시점 보정 |
| Blink frame/universal_global_scope.cc, timing/performance.cc | script/src/timers/mod.rs, src/script.rs, src/window.rs | queueMicrotask의 콜백 실행과 예외 처리, performance.now와 timeOrigin 일부, 창의 타이머 대기 시간 연동 |
| Blink frame/window.idl, local_dom_window.cc, dom/frame_request_callback_collection.cc 및 .h, scripted_animation_controller.cc | script/src/timers/frames.rs | 웹에 노출되는 콜백의 ID, 취소, 프레임별 실행 목록 확정, 표준 및 webkit 접두사 API |
| Blink page/page_animator.cc, animation/document_timeline.cc, Viz begin_frame_args.h | script/src/timers/frames.rs, src/engine.rs, src/browser.rs | 문서의 상대 시각과 기존 방식의 절대 시각, 기본 60Hz 간격, 비활성 탭의 프레임 보류 |
| Blink timing/time_clamper.cc 및 .h | script/src/timers/clock.rs | ClampTimeResolution, ThresholdFor, ToDouble, MurmurHash3, 부호 및 오버플로 처리 |
| Blink dom/document.cc, execution_context/execution_context.cc | script/src/main.rs | hidden과 visibilityState, visibilitychange 전송, 콜백 예외에 대한 error 이벤트 일부 |
| Blink html_srcset_parser.cc | src/blink/srcset.rs | 후보 구분, w·h·x 유효성 검사, 밀도 정규화와 중복 제거, 일반 및 구형 선택 방식, 고밀도 후보 재사용 |
| Blink css/parser/media_query_parser.cc, conditional_parser.cc, css/conditional_exp_node.cc, media_list.cc, media_query.cc | media/src/query.rs | 미디어 유형과 제한어, 중첩 조건의 참·거짓·미확정 처리, 목록 단위 오류 복구와 일부 직렬화 |
| Blink css/media_query_evaluator.cc, platform/geometry/layout_unit.h | media/src/query.rs | 길이와 해상도, 비율, 음수, 범위 연산자, 1/64 CSS 픽셀의 비교 허용 오차 |
| Blink css/media_query_matcher.cc, media_query_list.cc 및 .idl, media_query_list_event.h 및 .idl | script/src/media.rs | matchMedia, 목록별 조건과 콜백 유지, 변경 판정 및 이벤트, 이전 리스너 API |
| Blink page/page_animator.cc, dom/scripted_animation_controller.cc | script/src/timers/frames.rs, src/engine.rs, src/script.rs | 뷰포트와 배율 전달, 프레임별 resize 및 미디어 변경 이벤트 후 애니메이션 콜백 실행 |
| Blink sizes_attribute_parser.cc, sizes_math_function_parser.cc | media/src/lib.rs | 조건에 따른 길이 선택, 스칼라와 길이 구분, calc·min·max·clamp 계산 |
| Blink html_image_element.cc | src/blink/images.rs, src/blink/tree.rs | FindBestFitImageFromPictureParent, SelectSourceURL, SetBestFitURLAndDPRFromImageCandidate 일부와 DOM 연결 |
| Blink image_loader.cc, layout_unit.h, physical_size.h | src/blink/images.rs, paint/src/blink/layout_unit.rs | DensityCorrectedNaturalSize의 26.6 고정소수점 변환과 비트맵의 밀도 보정 |
| Blink natural_sizing_info.cc 및 .h | src/blink/natural_sizing.rs | SVG의 naturalWidth와 naturalHeight를 계산하는 ConcreteObjectSizeImpl과 300×150 기본 크기 |
| Blink float_rounded_rect.cc | paint/src/blink/rounded.rs | ConstrainRadii, IsRenderable, Radii의 Scale과 Outset |
| Blink paint_property_tree_builder.cc, contoured_border_geometry.cc, layout_unit.h | paint/src/render.rs, paint/src/blink/rounded.rs 및 layout_unit.rs | HTML 이미지에 대한 둥근 콘텐츠 영역, 테두리와 안쪽 여백 제외, SnapSizeToPixelAllowingZero |
| Blink physical_size.cc, layout_unit.h | paint/src/blink/replaced.rs 및 layout_unit.rs | LayoutRatioFromSizeF, FitToAspectRatio, 고정소수점 MulDiv |
| Blink layout_replaced.cc, layout_image_resource.cc | paint/src/blink/replaced.rs, paint/src/render.rs | ComputeObjectFitAndPositionRect, ApplyClampedZoom과 후보 밀도 보정 일부 |
| V8 src/strings/uri.cc, src/builtins/builtins-global.cc | script/src/uri.rs | encodeURI, decodeURI, encodeURIComponent, decodeURIComponent, escape, unescape의 UTF-16 입력, 변환과 오류 처리 |
| V8 src/numbers/conversions.cc, conversions-inl.h, src/runtime/runtime-numbers.cc, src/strings/char-predicates.h 및 .cc, src/init/bootstrapper.cc | script/number/src/lib.rs, script/src/numbers/mod.rs | parseInt의 진법 판별과 정수 누적, DoubleToInt32, 부호와 공백, parseFloat의 유효 접두사와 Infinity, 전역 함수 및 Number 속성 연결 |
| V8 src/base/numbers/strtod.cc, double.h, diy-fp.h, cached-powers.cc | script/number/src/decimal.rs 및 powers.rs | DoubleStrtod, DiyFpStrtod 및 BignumStrtod의 반올림 판정, 캐시된 10의 거듭제곱 87개 |
| V8 src/base/numbers/{dtoa,bignum-dtoa,fixed-dtoa}.cc 및 src/numbers/conversions.cc | script/number/src/dtoa.rs | 이진 가수와 지수 분리, BignumDtoa 경계 계산과 반올림, 고정 소수점 계산, 지수 표기, 2~36진수 변환 |
| V8 src/builtins/builtins-number.cc, number.tq 및 src/init/bootstrapper.cc | script/src/numbers/dtoa.rs | Number.prototype의 네 메서드, 수신 객체 검사와 인수 변환 순서, 자릿수 제한과 예외 |
| V8 src/numbers/conversions.cc의 InternalStringToDouble, DoubleToStringView | script/number/src 및 script/boa_string/src/{str,lib}.rs | 문자열 전체를 읽는 숫자 변환, JsString에서 f64로의 변환과 역방향 문자열 생성 |
| Skia src/core/SkColorPriv.h | src/skia.rs | SkAlpha255To256과 SkPMSrcOver의 8비트 채널 합성 |

Rust 쪽은 객체 수명, 문자열, 벡터와 메모리 할당에 Rust 및 Boa의 자료형을 사용합니다. 이식한 함수와 다른 라이브러리가 담당하는 부분을 구분해야 합니다. 예를 들어 URI 함수는 Rust로 옮겨 JavaScript 전역 함수로 등록했고, JS 파싱과 바이트코드 실행에는 여전히 Boa를 사용합니다. 픽셀 합성은 최종 출력 단계에 적용하며 전체 래스터화는 Vello가 담당합니다.

## 검증

저장소 최상위 디렉터리에서 실행합니다.

```sh
cargo test --workspace --locked
cargo test --workspace --locked --manifest-path script/Cargo.toml
./upstream/fetch.sh ../reference
python3 upstream/image-fixtures.py ../reference
python3 upstream/media-fixtures.py ../reference
python3 upstream/number-powers.py ../reference
python3 upstream/timer-fixtures.py ../reference
git diff --exit-code -- tests/upstream script/tests/upstream script/number/src/powers.rs
cmp script/tests/upstream/parse-int-float.js ../reference/v8/test/mjsunit/parse-int-float.js
cmp script/tests/upstream/hex-parsing.js ../reference/v8/test/mjsunit/hex-parsing.js
cmp script/tests/upstream/uri.js ../reference/v8/test/mjsunit/uri.js
for file in script/tests/upstream/number-tostring*.js script/tests/upstream/to-precision.js script/tests/upstream/unicode-string-to-number.js; do
    cmp "$file" "../reference/v8/test/mjsunit/${file##*/}"
done
wpt=../reference/third_party/blink/web_tests/external/wpt
cmp script/tests/upstream/testharness.js "$wpt/resources/testharness.js"
cmp script/tests/upstream/dom-constants.js "$wpt/dom/constants.js"
for file in script/tests/upstream/dom-collections/* script/tests/upstream/dom-collection-baseline/*; do
    cmp "$file" "$wpt/dom/collections/${file##*/}"
done
for file in script/tests/upstream/dom-nodes/* script/tests/upstream/dom-classes/* script/tests/upstream/dom-tags/* script/tests/upstream/dom-live-lists/*; do
    cmp "$file" "$wpt/dom/nodes/${file##*/}"
done
for file in script/tests/upstream/dom-events/*; do
    cmp "$file" "$wpt/dom/events/${file##*/}"
done
find script/tests/upstream/css script/tests/upstream/fonts script/tests/upstream/import-maps script/tests/upstream/url script/tests/upstream/webidl \
     script/tests/upstream/FileAPI script/tests/upstream/common script/tests/upstream/encoding \
     script/tests/upstream/webmessaging script/tests/upstream/streams script/tests/upstream/wasm script/tests/upstream/html script/tests/upstream/xhr script/tests/upstream/fetch -type f | while read -r file; do
    cmp "$file" "$wpt/${file#script/tests/upstream/}" || exit 1
done
rejections="$wpt/html/webappapis/scripting/processing-model-2/unhandled-promise-rejections"
find script/tests/upstream/rejections -type f | while read -r file; do
    cmp "$file" "$rejections/${file#script/tests/upstream/rejections/}" || exit 1
done
find script/tests/upstream/errors -type f | while read -r file; do
    cmp "$file" "$wpt/html/webappapis/${file#script/tests/upstream/errors/}" || exit 1
done
scripts="$wpt/html/semantics/scripting-1/the-script-element"
for file in script/tests/upstream/script-element/*.html script/tests/upstream/script-element-network/*.html; do
    cmp "$file" "$scripts/${file##*/}"
done
cmp script/tests/upstream/script-element-network/cacheable-script-throw.py "$scripts/cacheable-script-throw.py"
for file in script/tests/upstream/script-element-network/resources/*; do
    cmp "$file" "$scripts/resources/${file##*/}"
done
cmp script/tests/upstream/script-element/script-type-and-language-js.js "$scripts/resources/script-type-and-language-js.js"
find script/tests/upstream/modules -type f | while read -r file; do
    cmp "$file" "$scripts/${file#script/tests/upstream/modules/}" || exit 1
done
for file in script/tests/upstream/animation-frames/*.html; do
    cmp "$file" "$wpt/html/webappapis/animation-frames/${file##*/}"
done
for file in script/tests/upstream/cssom-view/*.html; do
    cmp "$file" "$wpt/css/cssom-view/${file##*/}"
done
./upstream/compare-media.sh ../reference
./upstream/compare-time.sh ../reference
./upstream/compare-events.sh ../reference
./upstream/compare-classes.sh ../reference
./upstream/compare-collections.sh ../reference
./upstream/compare-attributes.sh ../reference
./upstream/compare-select.sh ../reference
./upstream/compare-validity.sh ../reference
./upstream/compare-entry-list.sh ../reference
./upstream/compare-shadow.sh ../reference
./upstream/compare-flat-tree.sh ../reference
./upstream/compare-dom-rect.sh ../reference
./upstream/compare-cssom.sh ../reference
./upstream/compare-css-units.sh ../reference
./upstream/compare-css-dimensions.sh ../reference
./upstream/compare-css-typed-order.sh ../reference
./upstream/compare-rules.sh ../reference
./upstream/compare-keyframes.sh ../reference
./upstream/compare-effect-events.sh ../reference
./upstream/compare-playback.sh ../reference
./upstream/compare-iteration.sh ../reference
./upstream/compare-offsets.sh ../reference
./upstream/compare-overall.sh ../reference
./upstream/compare-animation-clock.sh ../reference
./upstream/compare-bitmap.sh ../reference
./upstream/compare-draw.sh ../reference
./upstream/compare-encode.sh ../reference
./upstream/compare-gradient.sh ../reference
./upstream/compare-pattern.sh ../reference
./upstream/compare-path.sh ../reference
./upstream/compare-text.sh ../reference
./upstream/compare-fonts.sh ../reference
./upstream/compare-font-ready.sh ../reference
./upstream/compare-font-tech.sh ../reference
./upstream/compare-font-invalidation.sh ../reference
./upstream/compare-stylesheets.sh ../reference
./upstream/compare-imports.sh ../reference
./upstream/compare-supports.sh ../reference
./upstream/compare-escape.sh ../reference
./upstream/compare-woff.sh ../reference
./upstream/compare-woff2.sh ../reference
sha256sum -c upstream/FONT-SHA256SUMS
./upstream/compare-mutations.sh ../reference
./upstream/compare-module-credentials.sh ../reference
./upstream/compare-modules.sh ../reference
./upstream/compare-form.sh ../reference
./upstream/compare-blob.sh ../reference
./upstream/compare-streams.sh ../reference
./upstream/compare-encoder.sh ../reference
./upstream/compare-memory.sh ../reference
./upstream/compare-headers.sh ../reference
./upstream/compare-response.sh ../reference
./upstream/compare-referrer.sh ../reference
./upstream/compare-opaque.sh ../reference
./upstream/compare-preflight.sh ../reference
./upstream/compare-cors.sh ../reference
./upstream/compare-location.sh ../reference
./upstream/compare-redirect.sh ../reference
./upstream/compare-ports.sh ../reference
./upstream/compare-request.sh ../reference
./upstream/compare-skia.sh ../reference
./upstream/compare-geometry.sh ../reference
./upstream/compare-numbers.sh ../reference
./upstream/compare-format.sh ../reference
```

- 일반 테스트에는 로컬 HTTP 서버, 실제 Rust JS 프로세스, 외부 스크립트의 지연 응답과 순서, MIME 차단, JS 비활성화, 경로가 빈 환경의 실행이 포함됩니다.
- Blink의 dom_timer_test.cc에서 JavaScript 문자열 4개를 추출해 원본의 6가지 시간 검사를 가상 시계에서 재현합니다. 0ms 예약, 반복 타이머의 기능 플래그 두 상태, 중첩 호출과 반복 호출 간격 `1, 1, 1, 1, 1, 1, 4, 4` 및 다음 예약의 초기화를 확인합니다. C++ 테스트 실행기와 가비지 컬렉션에 의존하는 Dispose 검사는 포함하지 않습니다.
- 실제 문서 두 개를 열고 시간에 따른 DOM 변경, 탐색과 탭 닫기에 따른 프로세스 종료를 검사합니다. 별도 헤드리스 테스트는 19ms와 20ms에서 제목, 본문, PNG 픽셀이 예상대로 바뀌는지 확인합니다.
- Blink의 C++ 테스트 파일 3개에서 원본 해시를 확인하고 입력과 기대값을 추출합니다. HTMLSrcsetParser 84건, SizesAttributeParser 106건, SizesMathFunctionParser 94건을 Rust 테스트 3개에서 비교합니다. JSON 데이터는 저장소에 포함되어 있어 일반 빌드와 테스트에는 Python이 필요 없습니다.
- 네 가지 너비와 배율 조합에서 HTTP 요청 목록, 자바스크립트로 읽은 이미지 속성, 실제 PNG의 색상과 표시 영역 경계를 검사합니다. 같은 문서에서의 창 크기 조절, 확대와 축소, 고밀도 후보 재사용은 별도 테스트가 담당합니다. 이 검사는 원본 Chromium 브라우저와의 화면 전체 비교를 포함하지 않습니다.
- V8의 원본 mjsunit/uri.js를 수정 없이 읽고 두 가지 검증 함수를 제공해 실행합니다. 별도 테스트는 잘못된 UTF-8, 홀로 남은 서로게이트와 모든 UTF-16 코드 단위의 escape 왕복을 확인합니다.
- V8의 mjsunit/parse-int-float.js 원본을 실행해 진법, 접두사, 형 변환 중 예외 순서, Number와 전역 함수의 동일성을 확인합니다. hex-parsing.js에서는 16진수 리터럴 6개의 입력과 기대값을 추출해 parseInt로 검사합니다. 별도 테스트는 유한한 binary64 지수 2,047개마다 가수 4개를 골라 총 8,188개 값을 십진수로 바꾼 뒤 복원합니다.
- PNG와 SVG를 가로세로 크기가 같은 원형 영역에 그려 테두리, 안쪽 여백과 내용의 색을 확인합니다. 안티앨리어싱 경계의 1.5 CSS 픽셀 이내는 이 비교에서 제외합니다. 다섯 가지 object-fit과 오른쪽 아래 정렬의 결과도 1배와 2배에서 검사합니다.
- `tests/scripts/frames.rs`에서 Chromium에 포함된 Web Platform Tests의 animation-frames 문서 10개를 실제 헤드리스 실행 파일로 엽니다. 원본 testharness.js를 인라인으로 삽입하고 testharnessreport.js 대신 완료 콜백으로 문서 제목에 결과를 기록합니다. 각 문서의 실행기 상태, 하위 검사 수와 실패 목록을 확인합니다. 총 14개 하위 검사는 ID 발급과 타이머 독립성, 호출, 중첩, 예외 보고, 실행 도중의 취소 및 타임스탬프를 다룹니다. 원본 파일의 라이선스는 WPT-LICENSE.md에 있습니다.
- 가상 시각 16, 17, 33, 34ms에서 제목과 PNG 픽셀을 검사합니다. 별도 테스트는 탭 전환, 마이크로태스크의 프레임 취소와 재예약, 표준 시각과 webkit 시각의 관계 및 ScriptedAnimationControllerTest.CoarsenedFrameTimestamps의 입력 5개를 확인합니다.
- `script/src/modules/import_map/tests.rs`에서 WPT import-maps/data-driven의 JSON 22개를 직접 읽습니다. 상위 테스트의 설정을 하위 사례에 적용해 파싱 56건과 주소 해석 228건을 검사합니다. 이 검사는 iframe과 postMessage를 사용하는 원본 HTML 실행기 없이 Rust 함수에 입력을 전달합니다.
- `tests/scripts/modules.rs`에서 원본 import-maps HTML 17개를 루프백 HTTP로 열고 35개 항목을 확인합니다. 서버가 log.js의 GET 매개변수를 치환하고 trickle(d1) 요청에 1초 지연을 적용합니다. 등록 순서, 외부 맵 오류 이벤트, 정확한 URL 범위에서 이미 해석된 이름의 유지, 정적 모듈 무결성을 검사합니다. 이 결과로 다운로드와 파싱의 병렬 실행을 검증할 수는 없습니다.
- `compare-referrer.sh`는 Chromium의 ReferrerPolicy 열거형과 MaybeStripToOrigin, URLRequestJob::ComputeReferrerForPolicy 함수를 추출합니다. 정책 8개, HTTP·HTTPS 두 호스트의 출발지와 목적지 각 4개, 정리된 URL 길이 32·4095·4096·4097·5000바이트를 조합한 640개에서 헤더 생략·출처·전체 URL 선택이 일치합니다. C++ 쪽에서는 GURL에 정리 후 길이와 출처를 제공합니다. URL 파싱, 사용자 정보와 조각 제거는 별도 Rust 테스트로 검사합니다.
- `compare-opaque.sh`는 Chromium의 CheckTainted, ShouldCheckCors, SetCorsFlagIfNeeded, CalculateResponseTainting을 추출합니다. 네 출처를 다섯 단계로 조합한 1,024개 경로에서 출처가 null로 바뀌는지와 응답 유형을 cors와 no-cors 모드별로 각각 5,120단계에 걸쳐 비교합니다. 출처는 서로 다른 정수로 표현합니다. HTTP(S) 요청을 검사하며 확장 프로그램 예외와 격리된 실행 영역은 제외합니다.
- `compare-preflight.sh`는 Chromium에서 ParseAccessControlMaxAge 및 StringToInt64와 정수 파서 코드를 추출합니다. 초 단위 시간 형식과 ASCII 공백 판별 함수를 제공해 100,017개 입력의 유효 기간을 비교합니다. 헤더 누락, 음수, 공백, 부호, 64비트 정수의 경계와 범위 초과를 포함합니다.
- `compare-cors.sh`는 고정한 Chromium의 CheckAccess를 추출해 HTTP(S) 요청의 허용 여부 360건을 비교합니다. 문서 출처 3종, 허용 출처 10종, 자격 증명 응답 값 6종과 자격 증명 모드 2종을 조합합니다. URL 유효성에 따른 거부 사유 구분과 네트워크 전체 동작은 이 비교에 포함하지 않습니다.
- `compare-location.sh`는 Chromium의 IsRedirectResponseCode, IsRedirect, HeadersContainMultipleCopiesOfField, EscapeNonASCII와 Escape를 추출합니다. 상태 코드 100~599와 Location 7종의 조합에 비ASCII 바이트 128종을 더한 3,628건을 비교합니다. C++ 쪽에서는 파싱된 필드를 전달하고 문자열 조회와 16진수 출력을 제공합니다. HTTP 메시지 자체의 파싱과 URL의 유효성 검사는 이 비교에 포함되지 않습니다.
- `compare-redirect.sh`는 Chromium의 ComputeMethodForRedirect를 추출해 메서드 10종과 HTTP 상태 코드 100~599의 조합 5,000건을 Rust와 비교합니다.
- `compare-ports.sh`는 Chromium의 kRestrictedPorts 배열에서 만든 65,536개 포트의 기본 허용 여부를 Rust의 HTTP 요청 검사와 비교합니다. 기업별 정책과 실험 설정에 따른 예외는 적용하지 않습니다.
- `compare-request.sh`는 Blink의 NormalizeMethod와 네트워크 계층의 IsForbiddenMethod, IsCorsSafelistedMethod, IsCorsUnsafeRequestHeaderByte를 추출합니다. HTTP 메서드 14종의 대소문자 조합 1,360개와 헤더 바이트 256개를 대조합니다.
- `compare-response.sh`는 Blink의 IsNullBodyStatus와 IsValidReasonPhrase를 추출해 16비트 상태 코드 65,536개와 UTF-16 코드 단위 65,536개의 허용 여부를 비교합니다. 서로게이트는 Rust에서 대체 문자로 변환한 뒤 거부하며, 실제 ByteString 변환에서도 허용하지 않습니다.
- `compare-headers.sh`는 Chromium의 IsTokenChar와 Blink의 IsValidHTTPToken, IsValidHTTPHeaderValue, NormalizeHeaderValue, IsHTTPWhitespace를 추출합니다. 두 바이트의 조합 65,536개에 대해 헤더 이름 허용 여부와 값의 공백 제거 결과 및 유효성을 대조합니다. C++ 테스트 어댑터가 Blink 문자열의 저장과 양 끝 순회를 대신합니다.
- `compare-encoder.sh`는 Blink의 `Encode16BitString`을 추출해 UTF-16 코드 단위 65,536개 각각에 대해 직전 상위 서로게이트가 없는 경우와 두 경계값인 경우를 검사합니다. 난수로 만든 연속 입력 20,000개를 더해 총 216,608회 출력 바이트와 보류 상태를 대조합니다. 비교 도구의 문자 인코딩에는 C.UTF-8 로캘의 libc를 사용하므로 Blink의 전체 코덱을 검사하지는 않습니다.
- `compare-memory.sh`는 V8의 EnforceUint32에서 숫자 변환 이후의 범위 검사와 정수 변환을 추출하여 경계값, 비정상 값과 난수 100,027개를 대조합니다. 또한 ResizeHelper의 범위와 정렬 검사, kWasmPageSize 상수를 추출하여 795개 경우를 일반 버퍼와 공유 버퍼 각각에 적용하고 성공 여부와 변경 후의 길이를 검사합니다. JS 객체에서 숫자를 가져오는 동작은 별도의 통합 검사로 확인합니다.
- `tests/scripts/wasm_memory.rs`는 Window 환경에서 Memory 관련 원본 WPT 11개 파일의 72개 항목을 실행합니다. 버퍼 형식 전환 11개를 포함해 63개가 통과합니다. 시험 중인 minimum 속성 및 type() 관련 9개 실패는 Chromium의 두 기대 파일과 일치합니다. 별도 회귀 검사로 재진입, BigInt 변환, 전송 실패 시 다른 배열 보존, grow(0), 기존 공유 뷰의 크기와 바이트 공유, 크기를 추적하는 뷰, 옵션 변환 중의 분리, 메모리 한도와 Web IDL 입력 검사를 확인합니다.
- `tests/scripts/streams.rs`의 인코딩 스트림 WPT 11개 파일은 114개 중 109개가 통과합니다. `decode-utf8.any.js`의 분리된 버퍼와 뷰도 실행합니다. 공유 뷰 5개는 TypeError로 실패하며 오류 문구까지 Chromium 기대 파일과 일치합니다.
- `compare-streams.sh`는 Blink의 GetDesiredSize, CanCloseOrEnqueue, ShouldCallPull 함수를 추출해 1,764개 상태에서 추가 읽기 여부를 대조합니다. FillPullIntoDescriptorFromQueue의 크기 계산 부분은 100,000개 입력으로 복사할 바이트 수와 최소 길이 충족 여부를 대조합니다. 쓰기 컨트롤러와 writer의 남은 용량, PipeToEngine의 CheckInitialState와 ShouldWriteQueuedChunks도 882개 조합으로 검사합니다. 총 102,646건이 일치했습니다. 이 검사는 JavaScript 콜백 순서나 복사 후 바이트 내용을 검증하지 않습니다.
- `compare-blob.sh`는 Blink의 ClampSliceOffsets, IsValidBlobType, NormalizeType 함수를 원본에서 추출합니다. 빈 파일, 음수 인덱스, 64비트 양끝값을 포함한 100,000개 범위의 시작과 끝을 대조합니다. 65,536개 UTF-16 코드 단위 각각의 MIME 유형 처리와 65,535자 및 65,536자 경계도 검사합니다. 문자열 저장과 ASCII 소문자 변환에는 독립 비교 프로그램의 어댑터를 사용합니다.
- `tests/scripts/streams.rs`에서 실행하는 Streams 원본 WPT 62개 파일의 Window 검사 1,111개 중 1,110개가 통과합니다. 비동기 반복 41개, 일반 스트림과 바이트 스트림의 tee 66개, 최소 읽기 길이 24개와 쓰기 스트림 190개가 포함됩니다. 파이프 230개와 변환 스트림 133개는 모두 통과합니다. 이전할 수 없는 WebAssembly 메모리 버퍼 검사 4개도 통과합니다. 남은 실패는 잘못된 type에 대한 RangeError 1개로 고정한 Blink 기대 파일과 일치합니다.
- 고정한 Chromium에 포함된 기대 파일이 실패로 기록한 검사 중 15개에서 Rust는 표준 기대값을 충족합니다. 비동기 반복자의 return.length는 1이며, 두 BYOB 요청을 모두 처리한 뒤 읽기 결과의 then 속성에 접근합니다. 변환 스트림에서는 취소 콜백 10개, 취소와 오류 및 종료의 순서 2개, 크기 계산 중 중단 1개에서 차이가 납니다. 이 결과를 Chromium과의 일치로 계산하지 않습니다.
- 자체 통합 검사는 UTF-8 문자를 청크 경계에서 분리하고 읽기부터 쓰기까지 GC 이후 잠금 해제와 데이터 보존을 확인합니다. preventAbort와 preventCancel을 켜고 연결을 끊었을 때 양쪽 스트림을 다시 사용할 수 있는지도 검사합니다. `examples/pipeline.html`에서 연속으로 기준을 바꾼 뒤 마지막 두 행의 합계가 26 mm인지 검사합니다.
- 별도로 `Blob-stream-byob-crash.html` 원본의 헤드리스 실행과 마지막 await 이후에 표시를 추가한 실행을 검사합니다. 자체 검사로 UTF-8 청크 경계, 미완성 입력, 70,000바이트 이상 읽기, 잠금 교체, 부분 요소에서의 오류와 분기 버퍼 독립성을 확인합니다.
- `tests/scripts/fetch.rs`에서 Headers 원본 WPT 8개 파일의 99개 항목이 모두 통과합니다.
- `tests/scripts/fetch.rs`와 `tests/scripts/network_fetch.rs`에서 Response 원본 WPT 22개 파일의 227개 중 214개가 통과합니다. 실패 13개는 Chromium의 원본 예상 결과 파일과 메시지까지 일치합니다. 빈 FormData에 44바이트의 종료 구분자가 남는 1개와 스트림 오류를 `TypeError: Failed to fetch`로 변환하는 12개입니다. 이 13개도 WPT 실패로 집계합니다. 여러 실행 영역 간 객체 처리와 아직 선택하지 않은 네트워크 검사는 이 집계에 포함하지 않습니다.
- `tests/scripts/request.rs`와 `tests/scripts/network_fetch.rs`는 Request 원본 WPT 14개 파일과 Headers의 추가 파일 2개를 실행합니다. 총 360개 중 355개가 통과합니다. 빈 FormData, 기존 요청의 본문 교체 2건, window 옵션 및 User-Agent 제한으로 인한 실패 5개는 Chromium의 예상 결과 파일과 메시지까지 일치합니다. no-cors 검사에서 JSON을 읽어 동적으로 등록하는 19개를 포함합니다.
- `tests/scripts/network_fetch.rs`에서 Fetch 기본 WPT 11개 파일의 171개 항목, 리디렉션 2개 파일의 25개 항목과 요청 취소 1개 파일의 18개 항목이 모두 통과합니다. data 및 about URL, HEAD 본문 제한, 본문이 없는 응답, Accept와 Accept-Language, UTF-8 디코딩, POST와 PUT 본문, 사용자 정의 메서드, 요청 헤더, 리디렉션 때 본문을 다시 보낼 조건과 횟수를 검사합니다. HTTP는 실제 로컬 TCP 서버와 브라우저를 거칩니다. 테스트 서버는 trickle.py와 bad-chunk-encoding.py의 지연과 본문 쓰기 패턴을 재현합니다. 형식이 잘못된 청크를 수신한 뒤 읽기와 reader.closed가 실패하는지도 확인합니다.
- 자체 HTTP 검사에서 서버는 페이지가 헤더를 확인할 때까지 첫 바이트 전송을 보류합니다. 첫 BYOB 읽기를 확인한 뒤 남은 바이트를 전송합니다. 복제된 스트림에서 두 청크에 걸친 UTF-8 문자도 검사합니다. 별도 연결에서는 종료 신호를 보내지 않은 상태로 읽기 취소와 AbortSignal 사유 전파를 검사합니다. Content-Length보다 짧은 응답, 4,000,000바이트의 정상 응답과 한도를 1바이트 초과한 응답도 확인합니다.
- 서버는 고정한 echo-content.py, method.py, inspect-headers.py, redirect.py, clean-stash.py에서 해당 검사에 필요한 동작을 Rust로 구현합니다. 리디렉션 횟수는 격리된 로컬 서버의 URL로 전달합니다. 자체 검사에서는 한글 줄바꿈과 바이너리를 포함한 multipart 본문을 308 전후에 바이트 단위로 비교합니다. 동시에 64 KiB를 채웠을 때의 요청 거부와 완료 후 한도 복원, 취소, 복제 및 재사용 거부도 검사합니다.
- 별도 통합 검사로 탐색 쿠키와의 분리, 리디렉션 모드 세 가지, 무결성 검증, 불변 헤더와 Set-Cookie 차단, 404 응답, 선행 취소와 늦게 도착한 응답 무시를 확인합니다. 현재 일반 HTTP 요청 헤더는 accept, accept-language, content-language, content-type, content-encoding, content-location, range, if-none-match, if-modified-since, cache-control, authorization, 별표와 x- 접두사 헤더만 허용합니다. 메서드 재정의 헤더 3종은 제외합니다. 응답의 statusText에는 상태 코드에 대응하는 표준 문구를 사용합니다. 사용자 정의 상태 문구, 쿠키 저장소 연동과 진행 중인 소켓 읽기의 즉시 중단은 미구현입니다.
- `tests/scripts/cors.rs`는 원본 CORS WPT 10개 파일에서 필터링 19개, 노출 헤더의 별표 3개, 다중 출처 6개, 사전 요청의 상태 코드 27개, 응답 문법 2개, 메서드·헤더 별표 처리 34개, 사전 요청 메서드와 헤더 조합 22개, 사전 요청 캐시 2개, CORS 기본 동작 15개, 사전 요청 생략 15개를 실행합니다. 145개가 통과합니다. 로컬 TCP 서버에서 WPT 호스트명과 포트를 치환하고 preflight.py 및 응답 헤더 설정에 필요한 동작을 구현했습니다. 별도 검사로 사전 요청에서 본문과 사용자 헤더 값이 빠지는지, 거부된 PUT이 전송되지 않는지, 복제된 응답이 cors 유형을 보존하는지 확인합니다.
- 원본 CORS WPT 6개 파일을 추가로 실행합니다. 출처 일치 17개, 리디렉션 후 Origin 20개, 주소에 포함된 사용자 정보 65개, 리디렉션 후 사전 요청 30개, 사전 요청과 리디렉션 순서 10개, 출처 변경 후 캐시 격리 2개가 모두 통과합니다. 이 16개 파일에서 총 289개입니다. 로컬 서버에서 redirect.py의 해당 동작을 구현하고 각 파일의 실제 요청 수도 검사합니다. 65번째 요청도 네트워크 검사까지 도달하도록 문서별 요청 한도를 64회에서 128회로 늘렸습니다.
- Referer 관련 원본 WPT 5개 파일의 180개가 통과합니다. `basic/referrer.any.js`에서 6개, `basic/request-referrer.any.js`에서 2개, `cors-preflight-referrer.any.js`에서 12개, `redirect-referrer.any.js`에서 32개, `redirect-referrer-override.any.js`에서 128개입니다. 로컬 서버가 OPTIONS와 본 요청에서 실제 받은 헤더를 돌려줍니다. 같은 출처 및 교차 출처로 리디렉션할 때 정보가 다시 늘어나지 않는지도 확인합니다.
- 추가 HTTP 검사에서 문서 응답의 마지막 유효 정책, 스크립트 사이의 meta 적용 순서, template 안의 meta 무시, 빈 referrer와 사용자 지정 URL을 확인합니다. 기본 정책은 strict-origin-when-cross-origin입니다. 동적 DOM 변경에 따른 정책 갱신, 탐색과 하위 리소스의 개별 정책은 미구현입니다. HTTPS에서 HTTP로 내려가는 요청은 정책 비교에서만 다룹니다. 실제 전송은 차단합니다.
- 자체 통합 검사에서 307이 PUT 본문을 보존하는지, 출처가 바뀌면 Authorization을 제거하는지, 사전 요청 거부 후 새 목적지에 본문을 전송하지 않는지 확인합니다. 리디렉션 전후에 최종 URL을 쿼리까지 동일하게 고정해 Origin이 null인 요청이 기존 허가를 사용하거나 덮어쓰지 않는지 확인합니다.
- 사전 요청 캐시에는 네트워크 클라이언트별로 문서 출처와 대상 URL을 키로 사용합니다. 현재 최상위 문서만 Fetch를 시작합니다. 하위 프레임 분리와 Chromium의 NetworkIsolationKey 전체는 미구현입니다. 대상 URL 길이가 1,024바이트 이상이면 저장하지 않습니다. 최대 1,024개까지 저장하고 새 키로 한도를 넘기면 10개를 비웁니다. 삭제할 항목은 Rust 해시 맵의 순서로 선택하므로 Chromium과 다를 수 있습니다.
- 단위 검사에서 정확히 5초가 지난 시점의 만료, 출처 구분, 권한 부족 시 항목 제거, 저장 한도를 확인합니다. HTTP 통합 검사에서는 캐시 모드와 인증 조건을 바꾸면서 실제 요청 13회와 OPTIONS 8회를 확인합니다. URL의 쿼리는 구별하고 프래그먼트는 무시합니다. 실제 응답에서 출처 허용 헤더가 사라지면 사전 요청이 캐시에 있어도 거부합니다.
- 같은 검사에서 mode-no-cors.sub.any.js의 4개와 CORP 원본 WPT 3개 파일의 20개가 통과합니다. Window에서 loopback HTTP와 HTTPS를 사용하고 고정한 hello.py 및 redirect.py 동작을 테스트 서버가 구현합니다. 자체 검사에서 404 응답의 내용이 숨겨지는지, 복제 및 리디렉션 이후에도 숨긴 정보가 보이지 않는지 확인합니다.
- HTTPS 검사는 Rustls와 RustCrypto를 사용합니다. 테스트 프로세스에만 `SSL_CERT_FILE`로 테스트 CA를 전달합니다. 별도 검사에서는 이 CA를 전달하지 않고 서버가 UnknownCA 경고를 받는지 확인합니다. `tests/scripts/tls/`의 공개 테스트용 인증서는 시스템에 설치하면 안 됩니다. 재발급이 필요할 때만 Python과 cryptography로 해당 폴더의 generate.py를 실행합니다. 테스트용 서버의 키는 공개 값이며 CA 개인 키는 보관하지 않습니다.
- 교차 출처 Fetch는 동일 호스트 또는 localhost, 127.0.0.1, [::1] 사이에서만 허용합니다. HTTP에서 HTTPS로의 요청을 허용하고 반대 방향은 막습니다. cors와 no-cors에서는 리디렉션마다 대상을 다시 검사합니다. same-origin 모드에서는 목적지의 출처를 바꾸는 리디렉션을 차단합니다. 접근 가능한 호스트 범위에서 CORP의 same-site는 같은 도메인 이름을 요구하며 IP 주소는 제외합니다. 전체 등록 가능 도메인 판별과 COEP·DIP 기본 정책, 주소 공간 판별, 쿠키 공유는 미구현입니다. include 모드의 허용 조건은 쿠키 전송 여부와 독립적으로 검사합니다.
- `tests/scripts/clone.rs`에서 고정한 원본 `structured-clone.any.js`와 보조 스크립트를 Window 환경으로 실행합니다. 152개 중 148개가 통과합니다. FileList 3개, ReadableStream 전송 1개가 실패합니다. Rust 검사는 이 결과를 별도로 집계합니다.
- 자체 검사로 Map과 Set의 열거 중 변경, 순환 구조와 키·값 방문 순서, RegExp와 기본값 래퍼의 내부 값, Error.cause의 자기 참조, 크기 변경을 추적하는 뷰와 고정 뷰의 별칭, 전송 도중의 크기 변경을 확인합니다. WebAssembly 메모리에서 복사한 가변 버퍼는 일반 배열 버퍼로 독립적으로 크기를 바꿀 수 있습니다.
- `tests/scripts/file_api.rs`에서 추가한 원본 WPT 11,771개 항목 중 11,710개가 통과합니다. File API의 JS 기본 검사 399개, FormData 40개, 메시지 포트 13개, 문자 인코딩 508개, 두 인코딩 파일의 쿼리별 검사 10,589개 및 헤드리스 HTML 네 문서의 74개가 모두 통과합니다. 나머지 네 파일은 148개 중 87개가 통과합니다. 표준의 실패 항목은 Rust 회귀 검사에서 따로 구별합니다.
- JS 검사는 HTML 본문이 있는 Window와 가상 시계에서 원본 testharness.js와 META에 지정된 보조 파일을 순서대로 실행합니다. `api-invalid-label`과 `textdecoder-fatal-single-byte`의 12개 변형은 실행기가 지정한 문서 주소의 `location.search`를 읽어 원본 subset-tests.js로 나눕니다. Worker 환경이나 실제 웹 탐색을 확인하는 검사는 아닙니다.
- `filereader_readAsText_blob_type_charset`은 3개 중 2개가 원본 Chromium 기대 파일과 같은 실패입니다. 명시한 인코딩이 없으면 Blob의 charset을 무시하고 UTF-8을 기본으로 사용합니다. 바이트 순서 표시가 있으면 우선합니다. `Blob-newobject` 4개와 `Blob-stream` 6개, `Blob-textStream` 8개가 통과합니다. 테스트 전용 요청에서 가상 시간과 testGc를 함께 켜면 Boa의 가비지 컬렉션을 직접 호출합니다. 공용 sab.js가 WebAssembly.Memory를 통해 공유 버퍼를 생성합니다. `encodeInto`, `textdecoder-copy`, `textdecoder-streaming`에서 각각 42개, 1개, 16개가 실패하며 테스트 이름과 오류 내용은 고정한 Chromium 기대 파일과 일치합니다.
- `tests/scripts/url.rs`는 아래 URL 기본 항목에 더해 원본 WPT 12개에서 URLSearchParams 관련 94개 항목을 Window 환경으로 검사합니다. 92개가 표준 기대값과 같습니다. 나머지 2개는 `data:space    ?test`처럼 경로 끝에 공백이 있는 주소에서 쿼리와 프래그먼트를 지우는 경우입니다. Chromium 156은 공백을 유지하고 WPT는 마지막 공백을 `%20`으로 바꾸길 기대합니다. `urlsearchparams-delete.any-expected.txt`와 실패 메시지 전체를 비교합니다.
- `compare-form.sh`는 Blink FormDataEncoder의 원본 함수 4개를 추출해 유니코드 스칼라 값 1,112,064개를 각각 키와 값에 넣습니다. 256쌍씩 묶어서 구분자를 포함한 모든 출력 바이트를 대조하고 다시 파싱해 원래 목록과 비교합니다. 텍스트 폼의 개행 정규화와 multipart는 이 검사에 포함되지 않습니다.
- `tests/scripts/events.rs`는 Web IDL의 DOMException WPT 6개에서 125개 항목을 Window 환경으로 검사합니다. 120개가 통과합니다. custom-bindings의 실패 1건은 원본 기대 파일과 일치하고 stack-accessor의 실패 4건은 원본 실패 6건의 일부입니다. Boa에 있는 `Error.prototype.stack` 접근자가 이 버전의 V8에는 없어서 속성 설명자 및 대입 결과를 검사하는 두 항목은 Rust에서만 통과합니다. 이 차이를 테스트에서 명시적으로 확인합니다.
- 별도로 WPT url-statics-parse, url-statics-canparse, url-tojson, url-setters-stripping 원본 네 파일에서 277개 항목을 JS 실행 프로세스의 Window 환경에서 검사합니다. 추가 HTTP 테스트는 base 요소의 교체, JSON 모듈 매핑, 동적 스크립트의 해시와 이벤트, HTML의 명시적 integrity 속성이 맵보다 우선하는 경우를 확인합니다.
- `tests/scripts/module_redirect.rs`는 import-meta의 원본 JS 3개를 Window의 외부 모듈로 실행하고 import-meta-resolve-importmap.html을 엽니다. url 3개, object 3개, resolve 7개와 import map 4개가 통과합니다. 원본 JS의 Worker 환경은 검증하지 않았습니다. 고정한 Chromium의 import-meta-url-expected.txt는 모듈의 URL 조각이 사라지는 1건을 실패로 기록합니다. Rust는 이 조각을 유지해 WPT의 표준 기대값을 충족합니다. 따라서 이 사례의 동작은 고정 버전과 다릅니다.
- 추가 HTTP 검사는 301·302·303·307·308, 20회와 21회 경계, 상대 및 동적 import, JSON, 범위가 있는 import map, URL 조각 상속·교체·초기화, 모듈별 실행 횟수와 캐시된 구문 오류의 파일명을 다룹니다. 세 출처 사이의 리디렉션에서 응답별 CORS, 출처가 null로 바뀐 뒤 쿠키 격리, Referer 축소, 거부된 응답 뒤에 요청을 보내지 않는지 확인합니다. 모듈이 가져오는 새 의존성은 문서의 원래 출처를 사용합니다.
- `tests/scripts/modules.rs`는 0.15에서 실패한 `nomodule-set-on-inline-module-script.html`을 포함한 WPT 41개 문서, 85개 항목을 루프백 HTTP 서버로 검사합니다. HTML과 모듈은 원본 그대로 제공합니다. testharnessreport.js는 결과 기록용 콜백으로 바꾸고, 두 Python 핸들러의 기본 지연·응답·HTTP 상태를 Rust에서 재현합니다. 원본 핸들러는 해시로 고정했습니다. 구문 오류와 실행 예외를 의도적으로 발생시키는 문서에서는 표준 오류에 기록된 예외와 별도로 WPT의 이벤트 대상, 순서, 객체 동일성 검사를 확인합니다.
- 0.16에서 실패한 `choice-of-error-1.html`과 `instantiation-error-3.html`부터 `instantiation-error-5.html`까지 4개 문서를 기본 검사로 옮겼습니다. 추가 회귀 검사는 경로가 다른 별칭으로 같은 변수를 공유하는 경우, 세미콜론 없이 끝나는 export 목록, 오류 파일과 메시지, 파일 요청 실패와 구문 오류가 함께 발생하는 경우, 동적 import 예외를 다시 던지는 경우를 다룹니다.
- `compare-module-credentials.sh`는 Blink의 GetCrossOriginAttributeValue 및 ScriptLoader::ModuleScriptCredentialsMode를 추출합니다. `use-credentials`의 대소문자 조합 16,384개와 속성 누락, 빈 값, 공백 등 9개에서 Rust와 자격 증명 모드가 일치합니다. C++ 테스트의 문자열 연산은 ASCII만 다룹니다.
- `tests/scripts/module_cors.rs`는 모듈 참조 주소 원본 WPT 8개 문서의 44개 항목을 검사합니다. HTTP와 HTTPS 루프백 서버에 호스트·포트·쿼리 변수를 치환하고 응답 헤더 파일과 referrer-checker.py의 동작을 적용합니다. 인라인 모듈과 외부 모듈의 정적·동적 import, 하위 요청의 응답 정책 상속과 HTTPS 상위 모듈이 HTTP 하위 모듈을 가져올 때의 참조 주소 생략을 확인합니다.
- 별도로 `crossorigin.html`이 지정한 하위 문서 8개를 각각 최상위 문서로 열고 load 시점의 로그를 부모 문서 원본의 기대값과 대조합니다. 허용된 스크립트의 ReferenceError와 헤더 누락·불일치로 인한 로드 실패를 구별합니다. iframe 탐색과 부모 프레임의 testharness 실행은 검증하지 않았습니다.
- 자체 통합 검사는 다른 포트의 JS·JSON 그래프, 자격 증명 모드 상속, 동적 삽입과 import, 탐색 쿠키 분리, 중복 응답 헤더와 무결성·MIME 불일치 차단을 확인합니다. 호스트는 검증한 응답에만 문서별 번호를 발급하고, 번호가 가리키는 상위 모듈에서 URL과 정책을 가져옵니다. 스크립트가 표시용 window.origin 값을 바꿔도 요청의 출처는 문서 URL에서 정합니다.
- `compare-modules.sh`는 고정된 Blink에서 FindFirstParseError 함수를 추출합니다. 모듈 6개로 구성한 그래프 512개에 진입점 4개씩을 적용해 구문 오류가 없거나 두 오류 중 어느 것을 먼저 선택하는지 총 2,048건을 비교합니다. C++ 쪽에서는 URL을 정수로 나타내고 파일 요청은 모두 성공한 것으로 두며 오류 두 개를 미리 지정합니다. Rust 쪽은 import 문과 구문 오류가 있는 코드를 실제로 파싱합니다. 이 비교에는 V8의 모듈 연결 및 실행이 포함되지 않습니다.
- 추가 검사는 URL 정규화, 상대 경로, 캐시된 모듈의 공유 값, JSON, BOM과 UTF-8 처리, 허용되지 않은 출처로의 리디렉션과 잘못된 MIME 및 상태 코드 거부, 타이머에서 시작한 동적 import와 예제 버튼의 대비율 변경을 다룹니다.
- `tests/scripts/bitmap.rs`에서 Window용 Base64 WPT 380개, ImageData 생성과 배열 동작 27개, MIME이 잘못 지정된 Blob과 큰 좌표의 ImageBitmap 검사 8개를 실행합니다. Base64는 원본 JSON을 HTTP로 가져오며 캔버스 검사는 원본 HTML과 공용 JS 및 CSS를 사용합니다. 자체 검사는 배열의 오프셋, 분리된 버퍼, 전송 도중의 재진입, 늦게 도착한 결과의 폐기와 최종 PNG의 픽셀을 확인합니다.
- `compare-bitmap.sh`가 고정 버전의 NormalizedCropRect와 ParseDstSize를 추출합니다. 폭과 높이의 부호 및 지정 여부를 바꾼 100,000건에서 정규화된 좌표와 크기를 비교합니다. C++ 참조 프로그램은 이 검사를 할 때만 빌드합니다. 디코딩, 보간 및 픽셀 합성 전체에 대한 일치 검사는 남아 있습니다.
- ImageData는 Uint8ClampedArray, Float16Array, Float32Array를 유지합니다. 그리기와 비트맵 변환에는 8비트 RGBA를 사용하므로 원본의 부동소수점 정밀도나 광색역을 유지하지 않습니다. colorSpaceConversion은 입력값만 검증합니다. `image` 크레이트의 보간 방식은 Skia와 다르며 사각형과 경로는 픽셀 중심의 포함 여부로 그립니다.
- `compare-supports.sh`는 Blink CSSSupportsParser의 조건 처리 반복문과 결과 연산자를 가져옵니다. 참, 거짓, 문법 오류를 나타내는 피연산자를 대역으로 제공해 8,192건을 비교합니다. 별도로 원본 단위 테스트의 AtSupports 및 WindowCSSSupports 21건을 실행합니다. 전체 Blink CSS 어휘 분석기나 속성 파서를 이 비교에 사용하지 않습니다.
- `compare-escape.sh`는 Blink의 SerializeIdentifier와 문자 이스케이프 함수를 추출합니다. UTF-16 문자 읽기와 출력 버퍼, 16진수 서식은 대역입니다. 65,536개 코드 단위를 순서대로 입력하고 ASCII 한 글자와 맨 앞 하이픈 조합, 서로게이트 쌍을 검사합니다. `tests/scripts/bitmap.rs`에서 원본 WPT `css/cssom/escape.html`의 10개 검사도 실행합니다.
- CSS.supports와 문서 글꼴 필터가 같은 Rust 판정기를 사용합니다. 선언과 선택자는 Stylo의 표준 모드 파서가 검사합니다. 조건 한 개에 최대 65,536바이트와 32단계 중첩을 허용합니다. 문서별로 2,048바이트 이하의 질의 512건까지 결과를 보관합니다. 실제 브라우저 프로세스가 연결되지 않은 단독 JS 테스트 실행기에서는 지원 질의가 거짓을 반환합니다.
- `font-format()`은 woff, woff2, opentype, truetype을 인식합니다. `font-tech()`은 features-opentype과 variations만 인식하며 가변 글꼴 축 제어 전체는 구현되지 않았습니다. 일반 스타일과 조건부 CSS 요청은 Stylo의 파서에서 같은 키워드 판정기를 호출합니다. 전체 CSS 조건식의 파서와 지원 범위는 여전히 Blink와 다를 수 있습니다. HTTP 검사에서 그리드 조건으로 가져온 CSS, 거짓 조건의 요청 생략, 중첩 조건의 글꼴, 동적 스타일 삽입 및 삭제를 확인합니다.
- `compare-imports.sh`는 Blink의 RuleSet::AddRulesFromSheet에서 가져오기 반복문을 추출해 파일 32개로 구성한 트리 1,024개의 처리 순서를 비교합니다. 파일 존재 여부와 미디어 조건, 지원 여부는 대역으로 제공하며 레이어의 우선순위는 비교하지 않습니다. 별도 Rust 검사에서 순환, 형제 간 중복 참조, 미디어 조건 변경, 늦은 가져오기 규칙을 다룹니다.
- `@import`를 해석할 때는 부모 CSS의 리디렉션 결과를 기준으로 상대 경로를 계산하고, 현재 경로의 최초 및 최종 URL과 비교할 때 조각 식별자를 제외합니다. 네트워크 응답 처리가 끝나기 전에 등록된 하위 요청을 추적합니다. HTTP 검사에서는 세 단계 CSS와 순환, 느린 하위 응답, 404 뒤 실행 재개, 글꼴 순서와 측정 폭을 확인합니다. 남산 달리기 예제의 420픽셀 및 840픽셀 너비 PNG를 동일한 인라인 CSS와 비교했습니다.
- `compare-stylesheets.sh`는 고정한 CSSStyleSheetResource::CanUseSheet에서 로컬 파일 분기를 제외한 HTTP 경로를 추출합니다. 오류 유무, 엄격한 검사와 느슨한 검사, 대소문자를 조합한 입력 8,192건을 비교합니다. 실제 HTTP 로더는 엄격한 검사만 적용합니다. Content-Type의 매개변수를 분리하는 과정은 이 비교에 포함되지 않습니다.
- 외부 CSS를 요청할 때 `Accept: text/css,*/*;q=0.1`을 보내고 이미 받은 응답에서 가져오기 경로와 미디어 조건, 글꼴 선언을 골라냅니다. 문서와 출처가 같은 최초 URL, 모든 리디렉션과 최종 URL을 확인합니다. 문서당 요청 URL 64개와 규칙의 JSON 크기 합계 4,000,000바이트를 한도로 둡니다. 같은 URL을 여러 번 받으면 마지막으로 전달된 규칙을 사용합니다. 가져오기 및 그룹 중첩은 각각 16단계까지 처리합니다. 규칙 목록당 최대 4,096개를 보관하며 한 번에 8,192개까지 순회하고 글꼴 선언은 1,024개까지 처리합니다. 모든 조건부 CSS 규칙의 일치, 캐스케이드 레이어 우선순위, 동적 링크 속성 변경과 `<base>`에 따른 링크 재해석은 미완성입니다.
- 실제 HTTP 검사에서 지연된 CSS 뒤의 일반 스크립트가 글꼴 이름을 DOM 순서로 읽는지, 최종 CSS 주소에 상대적인 WOFF2를 한 번만 요청하는지, Canvas 텍스트의 측정 폭과 링크 제거 뒤 나머지 객체의 동일성을 확인합니다. 다른 출처를 거쳐 돌아온 CSS와 일반 텍스트 응답은 글꼴 집합에 등록하지 않습니다. JavaScript 코드가 없는 문서에서도 사용한 WOFF2만 요청하는지 확인합니다.
- `compare-font-invalidation.sh`는 Blink의 StyleEngine에서 두 함수를 추출합니다. 문서 루트와 레이아웃 뷰를 대역으로 교체하고 글꼴 변경과 갱신을 65,536회 섞어 실행합니다. 각 단계의 보류 상태와 스타일 및 레이아웃 갱신 호출 여부를 대조합니다. 글자의 실제 모양과 전체 렌더링 순서는 이 비교에 포함되지 않습니다.
- Rust 렌더링 검사에서는 Ahem WOFF2를 적용한 문장의 높이가 24픽셀에서 48픽셀로 바뀌는지, 이름 변경과 삭제로 원래 높이와 잉크 픽셀 수가 복원되는지 확인합니다. 같은 글꼴 설정을 복제한 문서 사이의 격리, 로컬 글꼴 복원, 스타일 요소 제거, 점수판 클릭과 초기화, 잘못된 전송 길이와 문자 범위도 검사합니다.
- 스크립트 프로세스가 문서별로 로드한 단일 글꼴을 레이아웃에 전달합니다. 이미 보낸 파일은 같은 집합 안에서 다시 보내지 않습니다. 글꼴 이름은 512바이트, 문자 범위는 256개, 문서당 글꼴은 최대 64개, 파일 합계는 16,000,000바이트로 제한합니다. 계산된 스타일에서 최대 128가지 이름·너비·기울기·굵기 조합과 65,536바이트의 텍스트를 조회합니다. 생성 콘텐츠와 입력 칸의 텍스트는 조회에서 빠질 수 있습니다. 문서 레이아웃에 등록할 때는 각 범위의 최솟값을 쓰며 로컬 TTC와 속성이 일치할 때는 덮어쓰지 않습니다.
- `compare-woff2.sh`는 고정한 Chromium 소스의 WOFF2 디코더를 C++20과 시스템의 Brotli 개발 라이브러리로 빌드합니다. TripletDecode에서 모든 플래그와 첫 바이트의 조합 65,536건에 대해 x·y 변화량 및 소비 바이트 수를 대조합니다. ConvertWOFF2ToTTF의 출력과 Rust가 재구성한 파일 9개(컬렉션 2개 포함)를 통째로 비교해 1,036,612바이트가 일치했습니다. 이 비교는 OpenType Sanitizer의 개별 테이블 처리 전 단계까지입니다.
- 비교 대상에는 Chromium 웹 테스트의 Gentium 두 파일과 Noto Sans Mongolian 한 파일이 포함됩니다. 나머지 네 파일은 `script/tests/woff2`에 있습니다. 원본 CanvasTest.ttf에 글리프 변환을 적용한 경우와 생략한 경우, Ahem.ttf의 가로 메트릭을 변환한 경우, Rochester.otf의 CFF 윤곽을 사용합니다. 포함된 파일은 FontTools 4.61.1과 Brotli 1.1.0을 설치한 Python에서 `python3 upstream/woff2-fixtures.py`로 다시 만들 수 있습니다. Rust 빌드와 테스트에 이 생성 단계는 필요하지 않습니다.
- 실행 파일은 `brotli-decompressor`의 Rust 구현으로 압축을 풉니다. WOFF2 입력, 헤더에 명시한 sfnt 크기, Brotli 출력과 재구성 결과에 각각 4,000,000바이트 한도를 적용합니다. Chromium의 100배 압축률 제한을 적용하고 각 글꼴 안에서 중복된 태그, 4,096개 이상의 테이블, 지원하지 않는 변환 버전을 거부합니다. 파일 크기 한도와 잘못된 글꼴을 거부하는 범위는 Chromium과 차이가 있습니다.
- `collection-fixtures.py`로 Ahem과 CanvasTest 계열의 기존 파일에서 TTC 1개와 WOFF2 컬렉션 2개를 만듭니다. FontTools 4.61.1과 Brotli 1.1.0을 사용합니다. 컬렉션 안에서 순서가 다른 글꼴과 테이블을 공유하는 글꼴을 검사합니다. Canvas는 첫 글꼴을 따로 불러온 경우와 폭 및 모든 픽셀이 일치해야 합니다. 문서에서는 Ahem으로 두 줄에 걸쳐 표시되는지, HTTP에서는 두 번째 글꼴의 위치가 잘못되면 다음 URL을 시도하는지 확인합니다.
- 컬렉션 하나에 최대 64개 글꼴과 32,768개 테이블 항목을 허용합니다. WOFF2에서는 공유 테이블을 포함해 글꼴별로 반복 처리하는 총량에도 16,000,000바이트 한도를 둡니다. TTC 2의 서명 필드는 공간만 확인합니다. 글꼴별 디렉터리 중첩과 부분적으로 겹치는 테이블을 거부합니다. 이 제한은 원본과 다릅니다. 검사를 마치면 첫 글꼴을 독립 sfnt로 만들어 전달합니다.
- `compare-woff.sh`는 고정한 OTS의 ProcessWOFF, ProcessGeneric 중 테이블 중첩 검사까지의 부분, GetTableData를 추출합니다. 정상 입력 5,000건의 sfnt 버전과 태그별 길이·압축 해제 바이트, 잘못된 입력 15,000건의 거부 결과를 비교합니다. 같은 도구로 ProcessTTC와 ProcessTTF를 추출해 글꼴 순서와 개수, 버전, 오프셋이 다른 TTC 216건을 비교합니다. 180건은 양쪽 모두 거부했습니다. 36건은 첫 글꼴의 sfnt 버전과 전체 테이블이 일치했습니다. 독립 파일로 바꾸면 달라지는 head.checkSumAdjustment는 전체 체크섬으로 따로 검사합니다. 비교 프로그램을 빌드할 때만 C++20 컴파일러와 zlib 개발 파일이 필요합니다. 브라우저는 flate2의 Rust 백엔드를 사용합니다.
- CSS Fonts 원본 `format-specifiers-variations.html`의 48개 검사는 실제 Ahem.ttf에 여러 형식 힌트를 붙입니다. 유효한 힌트와 실제 내용이 다를 때도 바이트로 형식을 판별합니다. WPT의 pass.woff와 fail.woff는 서로 다른 글리프가 들어 있는 정상 글꼴입니다. 별도 검사에서 각 글리프의 픽셀, 측정 폭, HTTP 요청 순서, 손상된 압축 데이터, 원래 테이블의 체크섬과 전체 sfnt 체크섬을 확인합니다.
- WOFF 1 입력과 복원 결과를 각각 4,000,000바이트로 제한하며 태그 중복과 테이블 수 4,096개 이상을 거부합니다. Chromium의 크기 제한과 다릅니다. 스크립트를 끈 문서에는 Blitz의 기본 로더만 적용됩니다. 이 모드에서는 사용하지 않는 글꼴도 요청할 수 있습니다. `tech()` 힌트는 다음의 지원 목록을 따릅니다.
- `compare-font-tech.sh`는 Blink의 글꼴 형식과 기술 판정 함수, `tech()` 인수 반복문을 추출합니다. 토큰과 키워드 ID는 대역으로 제공하고 실험적 avar2 및 점진적 전송 플래그는 끕니다. 인용한 형식 이름 26개, 기술 목록 4,096개, 미지원 기술 6개 중 4,122건이 일치합니다. 나머지 6건은 features-aat, color-colrv0, color-colrv1, color-sbix, color-cbdt, palettes입니다. 알려진 차이의 목록이 바뀌거나 Blink가 거부한 입력을 받아들이면 검사가 실패합니다.
- `tests/scripts/paint.rs`는 스크립트를 끈 상태에서 글꼴 조건에 따라 바뀌는 픽셀을 1배와 2배 배율에서 확인합니다. `tests/scripts/bitmap.rs`는 중첩 가져오기, 지원하지 않는 기술과 잘못된 구문으로 인한 요청 생략, 실제 글꼴의 Canvas 측정 폭, 직접 생성한 FontFace의 상태와 오류를 확인합니다.
- `compare-fonts.sh`는 고정한 Blink의 글꼴 선택 자료형과 거리 계산 함수 세 개, 두 후보의 순위를 결정하는 `IsBetterMatchForRequest`를 추출합니다. 메모리 할당 매크로와 숫자 범위 제한 등은 비교 코드에서 제공합니다. 정수 굵기 1~1,000에 대한 거리 100,000건과 추가 후보 100,000쌍에서 양쪽 후보의 세 거리와 선택 결과가 일치합니다. 너비 100%, 기울기 ±14도와 0도, 굵기 400·500을 포함합니다.
- 글꼴별 범위의 두 끝값을 정렬한 뒤 0.25 단위로 비교합니다. 일치하는 서로 다른 범위가 동점일 때는 마지막으로 등록된 범위를 선택합니다. 원본 해시 맵의 순회 순서와 다를 수 있습니다. 같은 범위의 글꼴은 문자 범위로 구분합니다. 문서에는 단일 값으로 등록하므로 여러 파일을 불러온 후의 레이아웃과 가변 글꼴의 실제 축 적용은 원본과 다를 수 있습니다.
- `tests/scripts/bitmap.rs`에서 실제 HTTP로 네 후보 중 너비 78%, 기울기 −8도, 굵기 425.5에 맞는 한 파일만 한 번 요청하는지 확인합니다. 별도 검사에서 `fontStretch`의 변경과 복원, 각도 단위 변환, 소수 굵기와 잘못된 값의 거부를 검사합니다. `tests/scripts/paint.rs`는 스크립트를 끄고 1배와 2배 배율에서 TrueType 글꼴의 줄바꿈을 확인합니다.
- CSS Font Loading의 원본 HTML 17개 문서에서 64개 검사를 실행합니다. 테스트 서버가 `.sub.html`의 호스트 변수를 로컬 주소로 치환합니다. Canvas에서 실제 글꼴을 사용하는 원본 문서 78개도 검사합니다. 일반 Canvas와 OffscreenCanvas 각각 39개입니다. 원본 TTF 다섯 개와 OTF 한 개의 해시 및 라이선스는 `SHA256SUMS`, `NOTICES`에 기록했습니다.
- 위 78개 중 77개는 WPT 기대값과 일치합니다. 나머지 `2d.text.draw.fontface.notinpage.html`은 문서에서 쓰지 않은 글꼴을 `document.fonts.ready` 뒤에 처음 그립니다. 그 시점에는 아직 글꼴을 받지 못해 (5, 5)의 빨간색 값이 255입니다. 원본 HTML을 그대로 실행하고 Chromium 156의 [공식 결과](https://github.com/chromium/chromium/blob/cabfd9f86d24cac5d80b14fe5922086df8517f4d/third_party/blink/web_tests/external/wpt/html/canvas/element/text/2d.text.draw.fontface.notinpage-expected.txt)와 실패 문구 전체를 비교합니다. 별도 대조 실험에서 `document.fonts.load('67px CanvasTest', 'AA')`를 기다리면 같은 네 좌표의 색상 검사를 모두 통과합니다. 두 경우 모두 글꼴 파일은 한 번만 요청합니다.
- 별도 검사에서는 배열 뷰의 오프셋과 복사, 글꼴별 크기·높이 조정, 문자 범위, 로딩 중 등록 해제, 성공과 실패가 섞인 이벤트의 순서 및 읽기 전용 배열, 스타일 요소 수정, URI 기준 주소, HTTP 상태와 대체 URL을 확인합니다. 다른 출처로 가는 리디렉션은 두 번째 서버로 요청을 보내기 전에 차단합니다.
- 스크립트가 등록한 글꼴과 문서에 연결된 `@font-face` 규칙을 Canvas와 문서 레이아웃에 연결합니다. 글꼴 집합이나 Canvas에서 조회할 때와 DOM 변경을 전달할 때 스타일을 갱신합니다. `check()`는 다운로드를 시작하지 않습니다. `load()`와 그리기에서는 요청한 이름, 너비, 기울기, 굵기, 문자 범위를 확인합니다.
- Blink의 `FontFaceSetDocument::DidLayout`과 `ready`에 따라 초기 대기는 창의 load 이벤트가 끝난 뒤 해제합니다. 이미 이행한 Promise를 다시 읽을 때는 브라우저가 변경된 DOM과 스타일을 적용하고 텍스트에 해당하는 글꼴을 작업 프로세스에 알려 줍니다. `FireDoneEventIfPossible`도 완료 직전에 레이아웃을 갱신합니다. `FontFaceSet::FireDoneEvent`에서처럼 loadingdone과 loadingerror 처리기가 끝난 뒤 Promise를 이행합니다.
- `compare-font-ready.sh`는 고정한 C++ 소스에서 `ShouldSignalReady`와 `FireDoneEventIfPossible`을 추출합니다. 문서 뷰가 있을 때 갱신 전후의 로딩 상태, Promise 대기 여부, 미완료 글꼴 유무와 갱신 후 loading 이벤트 대기 여부를 조합한 128가지 조건에서 레이아웃과 완료 처리 호출 여부를 비교합니다. 이 비교에서는 레이아웃을 모의합니다. 별도로 `tests/scripts/bitmap.rs`의 `webfont_ready_` 검사 4개가 실제 HTTP 요청, 문자 범위, 글자 폭, DOM 수정, 이벤트 처리 중 추가 요청과 Promise 순서를 확인합니다.
- 동기 조회에서는 스크립트의 접근자 호출을 피하기 위해 style 객체에 직접 저장된 열거 가능한 문자열 값만 읽습니다. 한 번의 스크립트 실행 요청에서 레이아웃 조회는 최대 128회이며 각 JSON 메시지는 최대 8,000,000바이트입니다. 글꼴 사용량을 조사할 때 텍스트는 최대 65,536바이트, 글꼴 속성 조합은 최대 128개입니다. CSS 생성 콘텐츠, 실제 글리프별 대체 글꼴 선택, 모든 스타일 변경 경로와 화면 표시 시점의 일치는 검증하지 못했습니다.
- 바이너리는 Skrifa와 HarfRust에서 읽을 수 있는지, 기본 메트릭·문자 매핑·윤곽 테이블이 있는지 확인합니다. Chromium의 개별 OpenType 테이블 검증, 교차 출처 스타일시트의 글꼴 전달, 컬렉션에서 URL 조각으로 글꼴 선택, `local()` 검색, CORS 글꼴, 가변 축 적용, Worker와의 동기화는 지원하지 않습니다. 다른 출처의 읽기 권한을 부여하지 않으며 HTTP(S) 글꼴 다운로드는 이미지와 같은 크기·연결 제한을 사용합니다.
- `compare-text.sh`는 고정한 Blink의 `TextMetrics::GetFontBaseline`과 `Update`의 정렬 분기를 추출합니다. OpenType BASE 테이블의 별도 지정값이 없는 경우를 대상으로 여섯 기준선, 다섯 정렬, 두 방향을 조합한 60,000건의 x·y 오프셋을 비교합니다. 실제 글꼴 해석과 픽셀은 이 비교에서 다루지 않습니다.
- `tests/scripts/bitmap.rs`에서 2D 텍스트 Window WPT 원본 86개를 HTTP로 실행합니다. HTML Canvas 44개와 OffscreenCanvas 42개입니다. 정렬, 글꼴 구문과 저장된 속성, 커닝, 간격, 방향별 측정, 최대 너비 및 경로 보존을 검사합니다. 자체 검사는 한글 실측 경계와 픽셀, 아랍어 연결과 오른쪽 정렬, 클리핑·그라디언트·윤곽선, 변환 중 재진입, 상태 초기화와 엽서의 색상 전환을 다룹니다.
- 내장 글꼴 9개의 해시는 `FONT-SHA256SUMS`에 기록합니다. `unicode-bidi`로 시각 순서를 결정하고 HarfRust로 글리프를 배치하며 Skrifa로 윤곽을 읽습니다. 윤곽선의 픽셀당 표본 수는 4×4입니다. 한 번에 그리는 문자열은 UTF-8 16 KiB, 측정은 256 KiB까지 허용합니다. CSS 계단식 상속 전체, 언어별 글꼴 선택, 힌팅·가변 글꼴 축·세로쓰기 BASE 테이블, 글꼴 폭별 선택, 확장 TextMetrics의 글자 묶음 API는 남아 있습니다. ex·ch 단위는 0.5em으로 근사하며 소형 대문자 등은 해당 글꼴의 OpenType 기능이 있을 때만 적용합니다.
- `compare-path.sh`는 고정된 Skia에서 `SkPathBuilder::arcTo`, 벡터 길이 조절과 0에 가까운 값의 판정 코드를 추출합니다. 접선과 원뿔 곡선의 인자를 기록하는 테스트용 경로 객체로 10만 건을 생성합니다. Rust의 두 접점·가중치와 직선으로 대체하는 조건을 비교합니다. 점이 겹치거나 거의 일직선인 입력도 포함합니다.
- 경로와 선 스타일에 대한 원본 Window WPT 473개를 HTTP로 실행합니다. 일반 Canvas의 경로 203개와 선 스타일 33개, OffscreenCanvas의 경로 204개와 선 스타일 33개입니다. 좌표 변환 뒤 클리핑은 두 종류의 Canvas에서 각각 원본 테스트 문서와 참조 문서의 전체 렌더링 픽셀을 비교합니다. Worker에서 실행하는 변형은 포함하지 않습니다.
- 현재 경로는 명령을 호출할 때, 별도 `Path2D`는 그릴 때 좌표를 변환합니다. Rust의 `svgtypes`로 SVG 경로 명령을 읽고 `tiny-skia-path`로 점선과 외곽선을 생성합니다. 원호를 3차 베지어로 근사하고, 그리기와 점 판정에 같은 세분화 결과를 씁니다. 한 베지어 구간당 분할 깊이는 12단계로 제한합니다. 극단적인 배율에서 좌표 범위를 제한하며, 가장자리의 부분 픽셀과 모든 SVG 오류 처리에 대한 일치는 검증하지 않았습니다.
- `compare-pattern.sh`는 Blink에서 반복 문자열 해석, 2D 행렬 사전 검증과 기본값 처리, 원호의 시작각과 끝각 보정 함수를 추출합니다. 반복 문자열 10개, 행렬 입력 10만 건, 시계 방향과 반시계 방향 각도 10만 쌍을 Rust와 대조합니다. 렌더링은 별도 검사합니다.
- Chromium의 `2d.pattern.*` Window WPT 원본 92개를 HTTP로 실행합니다. 일반 Canvas 52개와 OffscreenCanvas 40개입니다. `tests/scripts/bitmap.rs`에서 닫힌 ImageBitmap의 픽셀 유지, 상태 저장 후 패턴 변경, 겹치는 별칭과 getter 호출 순서, 필터 경계, 원호, 단청 예제의 전환도 검사합니다. 3×2 타일의 축 교환과 반전, 이동, 반복 방식 조합 288개에 대해 픽셀 27,648개의 색과 알파를 별도로 확인합니다.
- SVG 파일의 너비·높이가 0인 경우와 SVG image 요소로 외부 이미지를 읽는 경우를 다룬 나머지 5개 문서는 미검증입니다. `createElementNS`로 만든 SVG image의 초기 상태는 처리하지만 SVG 이미지 로딩과 XML 이름 검증 전반은 구현하지 않았습니다. 출처가 다른 픽셀 읽기는 계속 제한합니다. Skia의 가장자리 처리, 보간 정밀도와 모든 픽셀이 일치하는지는 검증하지 않았습니다.
- `compare-gradient.sh`는 Blink의 색상 위치 추가·정렬 함수와 Skia의 단위 각도, 반지름, 같은 반지름을 갖는 두 원의 위치 계산 및 색상 구간 선택 코드를 추출합니다. 스칼라 연산으로 10만 건을 생성해 Rust와 대조합니다. 색상 구간 검사는 같은 위치를 반복해 넣고 해당 위치의 색상 인덱스를 대조합니다. 서로 다른 반지름의 비동심원은 Rust에서 이차방정식을 풀어 반지름이 양수인 마지막 원을 선택하며, 이 경우는 WPT와 별도 픽셀 검사로 확인합니다.
- `tests/scripts/bitmap.rs`에서 Canvas 그라디언트 WPT 104개 문서를 변경 없이 실행합니다. HTML Canvas 53개와 Window의 OffscreenCanvas 51개입니다. 그라디언트 수정 후 상태 복원, 색상 변환 중 재진입, 경로를 만든 뒤 좌표계 변경, 90도 단위 회전과 예제의 색상 전환도 검사합니다. 일반 경로의 stroke, 글자, 보간 방식 선택 속성 및 Worker 검사는 포함하지 않았습니다.
- 그라디언트의 기존 CSS 색은 sRGB에서, 지원하는 새 색 구문이 포함된 경우에는 Oklab에서 보간합니다. `color-mix`의 중첩 표현식, 상대 색상의 산술식과 광색역 출력은 지원하지 않습니다. 정밀도가 낮은 경계 사례와 디더링, Skia의 모든 렌더링 경로에 대한 픽셀 일치는 검증하지 않았습니다.
- `compare-encode.sh`는 고정한 Blink의 MIMETypeRegistry, ImageEncoderUtils 및 ComputeJpegQuality를 작은 문자열 어댑터와 함께 빌드합니다. MIME 대소문자와 지원하지 않는 형식, 품질 경계 및 임의의 64비트 부동소수점 입력을 섞은 100,000건에서 MIME과 JPEG 품질 선택을 대조합니다. JPEG의 픽셀과 인코딩 바이트 전체를 대조하는 검사는 아닙니다.
- `tests/scripts/bitmap.rs`로 실행한 추가 Window용 WPT는 원본 HTML 203개 문서의 검사 216개입니다. 내보내기 24개, OffscreenCanvas 생성 및 제어권 이전 6개, 크기와 초기화 32개, 픽셀 17개, 상태 16개, 변환 22개, 이미지 그리기 25개, 합성 74개입니다. 자체 검사에서는 Blob을 다시 디코딩해 픽셀을 읽고, MessagePort와 구조화 복제에서 전송 후 상태 및 인자 변환 중 재진입을 확인합니다.
- `imageBitmapRendering-transferFromImageBitmap`과 `-flipped`는 원본 테스트 문서 및 기대 결과 문서 네 개를 640 × 500으로 렌더링합니다. 기준 그림에 빨강, 초록, 파랑 영역이 있는지 확인하고 각 쌍의 RGBA 전체를 대조합니다. 별도의 `createImageBitmap-drawImage-closed.html`에서는 같은 출처의 PNG를 읽고 닫힌 비트맵의 그리기 오류를 확인합니다. 누락된 상대 경로 `/html/canvas/element/images/red.png`와 없는 이미지 검사용 경로는 404로 응답합니다.
- 두 로컬 HTTP 서버에서 A → A와 A → B → A를 비교합니다. HTML 이미지의 경우 모든 경유지가 문서와 같은 출처일 때만 원본을 스크립트에 전달합니다. 동적 요청은 Fetch의 same-origin 모드로 제한합니다. 읽기 제한을 표시하는 Canvas 상태의 전파, SVG·비디오 입력, 이미지 전용 CORS 요청과 완전한 로딩 이벤트 순서는 남아 있습니다. 이미지의 width와 height는 속성값 또는 고유 크기이며 CSS 레이아웃 계산을 동기화하지 않습니다.
- OffscreenCanvas는 현재 Window에서 실행합니다. 표시할 변경을 작업 하나에 합치므로 다른 스레드의 동기화 및 프레임 전달 순서까지 검증하지 않았습니다. WebP는 항상 무손실입니다. 창의 이름 조회는 같은 문서에 연결된 요소를 대상으로 하며 하위 탐색 컨텍스트, 다른 출처의 창과 이름 속성 열거는 미구현입니다.
- `compare-draw.sh`는 Blink의 AdjustRectForCanvas와 ClipRectsToImageRect, gfx의 RectF::Contains, RectF::Intersect, SizeF의 작은 길이 처리 코드를 임시 참조 프로그램에 추출합니다. 100,000쌍의 입력 사각형에 대해 두 출력 사각형의 좌표와 크기, 빈 영역 처리를 Rust 결과와 비교합니다. 실제 Skia 그리기 단계는 이 비교에 포함되지 않습니다.
- `tests/scripts/bitmap.rs`에서 고정한 원본 HTML 138개를 로컬 HTTP 서버로 제공하여 이미지 그리기 35개, 합성 74개, 좌표 변환 22개, 상태 저장과 복원 16개를 검사합니다. 원본 페이지의 PNG와 fetch, Blob, createImageBitmap 호출을 유지합니다. 통과 기준은 원본 스크립트의 단언입니다. 별도로 확대할 위치의 픽셀, 투명한 색의 보간, 같은 캔버스로 복사, 클리핑 교차와 재진입을 검사합니다.
- Canvas의 숫자 여섯 개를 받는 행렬 변환과 초기화를 지원합니다. 3D 행렬, 필터 품질 단계, 혼합 모드, 부분적으로 덮인 픽셀의 정밀도는 남아 있습니다. 경로는 명령 호출 시점의 좌표로 저장하며 상태를 복원해도 유지합니다. 크기를 바꾸면 경로와 저장된 클리핑 영역을 함께 초기화합니다.
- `tests/scripts/rejections.rs`는 Window용 WPT 9개 문서에서 빈 Blob을 디코딩하는 3건을 포함해 58개 모두 통과합니다. 두 번째 출처는 localhost이며 Python 응답 본문과 CORS 헤더를 Rust 서버에서 재현합니다. 문서 준비 단계, 애니메이션 프레임, Promise 20개씩의 일괄 처리와 지연된 예외 처리 순서를 확인합니다.
- 별도 검사에서는 같은 URL을 CORS 설정을 바꾸어 두 번 실행하고 즉시 거부, 후속 콜백, 타이머에서 공개되는 이벤트를 확인합니다. 스트림의 내부 Promise, 이벤트 취소, 약한 참조의 수집과 개수 제한도 검사합니다. 다른 실행 영역 사이의 전파, Worker 전역, 개발자 도구의 콘솔 기록과 철회, 복합적인 교차 출처 콜백의 전체 일치 여부는 검증하지 않았습니다.
- `tests/scripts/errors.rs`는 WPT의 창 환경 25개 문서에서 50개 항목을 검사합니다. 48개는 통과하며 `compile-error-same-origin-with-hash.html`과 `runtime-error-same-origin-with-hash.html`의 각 1건은 Chromium의 예상 실패 파일과 대조합니다. 오류 파일명에 빈 URL 조각이 남지 않아 발생하는 차이입니다. 테스트 서버는 www1 하위 도메인을 localhost로 대체하고 any.js를 창에서 실행합니다. 추가 검사에서 같은 URL의 공개·비공개 스크립트가 만든 콜백과 중첩 호출, eval, Function, MutationObserver, requestAnimationFrame에서 예외 정보가 노출되는지 확인합니다.
- `tests/scripts/classic.rs`는 두 루프백 주소에서 WPT의 crossOrigin과 referrerPolicy 속성, 404와 503 응답 처리 4건을 실행합니다. `muted-errors.sub.html`은 iframe으로 공유 캐시를 채워야 하는 3번만 제외하고 6건을 실행합니다. 테스트 서버가 WPT 변수와 리디렉션을 처리하며 Python 리소스의 응답 본문을 읽습니다. 별도 검사에서 동적 삽입, 쿠키 격리, CORP, 자격 증명, 무결성, 오류 주소, 타이머 안의 import 및 실제 Referer 헤더를 확인합니다.
- `tests/scripts/parser.rs`는 WPT the-script-element의 HTML 12개와 공용 JS 1개에서 총 525개 항목을 검사합니다. 보조 JS를 HTML에 삽입할 때 주석 속 스크립트 종료 태그를 이스케이프합니다. 저장소에는 원본을 보존합니다. 통합 검사는 배포와 같은 release JS 실행 파일을 사용합니다. 최적화가 없는 debug 실행 파일은 한 문서에서 456개 항목을 실행하다가 CPU 2초 제한을 넘었습니다. 실행 제한은 두 빌드에서 동일합니다.
- 별도 검사에서 스크립트 중첩 시 currentScript 복원, 파싱 중 기존 노드와 이벤트 리스너 보존, 파서 변경 순서, 비활성 템플릿, 모듈의 실행 순서와 범위, 로컬 파일 가져오기 차단을 확인합니다.
- `compare-effect-events.sh`는 `animation/css/css_animations.cc`의 `StartTimeFromDelay`, `IntervalStart`, `IntervalEnd`, `IterationElapsedTime`을 추출해 컴파일합니다. 지연 4종, 재생 시간 3종, 반복 횟수 3종의 조합마다 JavaScript가 받은 이벤트별 경과 시간을 비교합니다. 정확한 이진 소수를 사용하며 정방향, 종료 지연과 반복 시작 오프셋이 0인 경우를 검사합니다.
- `compare-playback.sh`는 Blink `animation/animation.cc`의 `CalculateStartTime`과 `CalculateCurrentTime`을 추출해 컴파일합니다. 활성 문서 타임라인, 재생 속도 1, 밀리초 단위 실수로 범위를 제한했습니다. 시각 6개와 설정값 6개를 조합한 36건에서 Rust 브라우저가 JavaScript로 값을 설정하고 읽은 결과와 대조합니다.
- `compare-iteration.sh`는 `animation/timing_calculations.cc`에서 허용 오차 함수와 진행률, 반복 인덱스, 방향 계산 함수를 추출해 컴파일합니다. 밀리초 단위 시간과 세 구간, 지속 시간 4종, 횟수 6종, 시작점 4종과 방향 4종을 조합한 2,688개 입력을 Rust와 대조합니다. 입력으로 주어진 구간과 활성 시간의 계산은 이 비교에 포함되지 않습니다.
- `compare-offsets.sh`는 `animation/keyframe_effect_model.cc`의 `KeyframeEffectModelBase::GetComputedOffsets`를 추출합니다. 키프레임 0~6개에 위치 생략과 숫자 0, 0.125, 0.5, 0.9, 1을 조합해 순서가 유효한 4,424개 입력을 비교합니다. 스크롤 타임라인의 이름 있는 범위는 제외합니다.
- `compare-overall.sh`는 `animation/animation.cc`의 `Animation::overallProgress`를 추출합니다. 효과 유무, 미지정 시각을 포함한 현재 시각 15종과 0 및 무한대를 포함한 종료 시각 7종의 조합 210개에서 진행률과 미결정 상태를 대조합니다.
- `compare-animation-clock.sh`는 `animation/animation_clock.cc`에서 `UpdateTime`과 `CurrentTime`을 추출합니다. 시작 시각 5종, 시각 차이 11종에 동적 갱신 허용 여부와 작업 변경 여부를 조합한 220건을 확인합니다. 각 입력에서 같은 작업 안의 두 번의 조회, 다음 작업에서의 조회, 과거 프레임을 전달한 뒤의 조회를 대조합니다.
- `compare-keyframes.sh`는 Blink의 `StyleRuleKeyframes::FindKeyframeIndex`, `StyleRuleKeyframe::CssText`, `CSSKeyframesRule::cssText` 본문을 컴파일합니다. 정규화한 선택자 5종을 네 자리씩 배치한 625개 블록의 직렬화와 3,125번의 검색을 대조합니다. 입력 파싱과 이름 이스케이프는 비교 대상에서 제외했습니다. 이름은 `slide`로 고정합니다.
- `compare-rules.sh`는 Blink의 `CSSStyleRule::cssText`와 `CSSGroupingRule::AppendCSSTextForItems`를 그대로 컴파일합니다. 이미 직렬화된 선택자, 선언 블록과 자식 규칙을 넣어 빈 항목 처리, 줄바꿈, 들여쓰기를 포함한 896가지 문자열을 대조합니다.
- `compare-cssom.sh`는 Blink의 `HasWebkitPrefix`와 `ParseCSSPropertyID`를 원본에서 추출해 컴파일합니다. `css_properties.json5`에서 만든 변형과 예외를 포함해 3,229개 이름의 변환 결과를 Rust와 비교합니다. 비교 범위는 실제 속성 ID를 조회하기 전까지입니다.
- `compare-dom-rect.sh`는 Blink `geometry/dom_rect_read_only.h`의 네 방향 경계 접근자와 `geometry_util.h`의 최솟값·최댓값 계산을 원문 그대로 컴파일합니다. 좌표와 치수에 각각 10개 값을 넣은 10,000가지 조합을 Rust와 대조합니다. NaN은 두 결과가 모두 NaN인지 확인하고, 다른 수는 부호 있는 0과 무한대를 포함해 64비트 표현이 같은지 확인합니다.
- `compare-flat-tree.sh`는 `dom/flat_tree_traversal.cc`의 `FlatTreeTraversal::TraverseChild` 본문을 추출합니다. 자식 4개를 두 슬롯 중 하나에 배정하거나 제외한 81가지 경우에 슬롯 순서, 배정 순서, 두 슬롯의 대체 자식 유무를 조합합니다. 총 1,296가지에서 일반 부모, 호스트, 슬롯 둘의 첫 자식과 마지막 자식을 Rust 레이아웃에 전달되는 트리와 비교합니다. 어댑터가 배정 목록을 제공하므로 배정 알고리즘 자체는 별도 WPT에서 검사합니다.
- `compare-shadow.sh`는 고정된 Blink 소스에서 `IsValidShadowHostName`, `Node::TreeRoot`, `Node::ShadowIncludingRoot`, `Node::getRootNode` 본문을 추출합니다. WPT의 HTML 태그 이름 111개를 소문자와 대문자로 비교합니다. 16단계로 중첩한 트리에서 문서 연결 여부 두 가지, 노드 50개, composed 생략과 false 및 true를 조합해 루트 조회 300건을 비교합니다. C++ 어댑터가 각 노드의 부모, 호스트, 문서 및 트리 소속을 제공합니다. 사용자 정의 요소 이름과 화면 배치는 이 비교에서 제외합니다.
- `compare-entry-list.sh`는 선택 목록, 버튼, 일반 입력, 체크박스, 숨겨진 입력, 제출 및 이미지 입력을 처리하는 Blink 함수 본문 9개를 추출합니다. 제출 버튼, 이름 유무, 체크 상태, 텍스트 방향, 옵션별 선택 및 비활성 상태 등을 조합한 4,096가지 경우에 Rust가 만든 이름과 값의 순서를 대조합니다. C++ 어댑터에서 컨트롤의 순서와 이미지 좌표 (0, 0)를 고정합니다. 이 비교에서는 레이아웃, 이벤트, 파일 내용과 네트워크 전송을 검사하지 않습니다.
- `compare-validity.sh`는 Blink의 `HTMLSelectElement`, `ListedElement`, `ValidityState`에서 함수 본문 10개를 추출합니다. 옵션 두 개에 대해 multiple, required, disabled, 사용자 지정 오류, size 0~3, 선두 hr, 첫 값의 유무, 각 옵션의 선택 여부를 조합한 1,024가지 상태를 비교합니다. 비교 항목은 안내 옵션 여부, 필수 값 누락, 사용자 지정 오류, 유효성, 메시지의 종류입니다. C++ 어댑터는 첫 목록 항목과 검사 대상 여부를 제공하고 지역별 문구 대신 메시지의 종류만 구분합니다. 실제 선택 변경은 별도의 `compare-select.sh`에서 비교합니다.
- `tests/scripts/dom.rs`는 `dom-validity`의 WPT HTML 원본 46개와 `support/validator.js`로 933건을 검사합니다. 별도 테스트는 검사 도중 다른 입력란을 제거하고 새로 추가하는 경우, 폼 외부의 입력란, submitter 검사, 중첩 호출, 사용자 지정 메시지의 줄바꿈과 UTF-16 처리를 확인합니다. 렌더링 테스트에서는 옵션 선택과 사용자 지정 오류 변경 전후에 form과 fieldset의 배경색을 픽셀로 비교합니다.
- `compare-select.sh`는 Blink의 `HTMLSelectElement`와 `HTMLOptionElement`에서 초기화, 인덱스 조회와 설정, 선택 상태 변경을 담당하는 함수 본문 9개를 추출합니다. 세 옵션의 기본값과 비활성 여부, multiple과 size를 조합한 256가지 목록에서 인덱스 5개와 선택 조작 8가지를 적용합니다. 각 순서에서 초기화 직후, 인덱스 설정 후, 옵션별 대입 후와 다시 초기화한 뒤 총 61,440개 상태를 대조합니다. 각 상태에는 첫 선택 인덱스와 각 옵션의 선택 여부 및 스크립트 대입으로 기본값과 분리됐는지가 포함됩니다. C++ 어댑터는 평면 목록을 사용하며 팝업, 스타일, 접근성, 자동 완성과 이벤트 전달을 생략합니다.
- `tests/scripts/dom.rs`는 `dom-select`의 WPT 원본 29개와 도우미 파일 1개로 194건을 검사합니다. 별도 검사에서는 폼 초기화 취소와 재진입, 다른 목록으로 이동, 네임스페이스, 잘못된 인덱스와 삽입 위치를 다룹니다. 두 프레임에서 `option:checked`의 조회 결과와 픽셀을 확인합니다. `src/engine.rs`에서는 `examples/palette.html`의 다음 잉크, 옵션, 초기화를 차례로 클릭해 텍스트와 색을 비교합니다.
- `compare-attributes.sh`는 Blink의 `NamedNodeMap::NamedPropertyEnumerator`, `NamedPropertyQuery`, `AttributeCollection::FindHinted`와 `FindWithPrefix` 본문을 추출합니다. 요소와 문서의 HTML 여부에 따라 네 속성에 대소문자, 접두사, 비ASCII 문자, 숫자와 메서드 이름을 조합합니다. 16,384가지 입력에서 각 이름의 존재 여부, 처음 나온 순서, 원래 이름과 소문자 힌트로 조회한 인덱스 131,072개를 비교합니다. 테스트 어댑터는 Blink의 문자열과 배열을 단순화하며 열거 결과에서 중복을 제거합니다. 프로토타입에 같은 이름이 있는 경우는 JS 테스트에서 별도로 검사합니다.
- `tests/scripts/dom.rs`에서 `dom-attributes`의 WPT 원본 11개 파일과 도우미 2개를 사용해 131건을 검사합니다. `dom-attributes-partial/namespaced-attribute-mutations.html`에서는 24건 중 23건이 통과합니다. `attributes_namespace_regressions`는 이름공간이 있는 slot 속성이 배정에 영향을 주지 않는지 검사하고 iframe 주소 처리에서 남은 실패 한 건의 이름을 확인합니다. 이름공간이 있는 type과 selected 속성은 입력 유형과 옵션의 선택 상태를 바꾸지 않습니다. 접두사를 바꾸는 `setAttributeNodeNS`는 Blink의 `Element::SetAttributeInternal`처럼 기존 속성의 이름을 유지하고 값과 노드 연결을 바꿉니다. `AttributeCollection::FindHinted`는 접두사가 없는 속성을 먼저 찾습니다. 이 때문에 WPT와 다른 3건은 `dom-attributes-baseline/Element-setAttributeNodeNS-expected.txt`와 실패 문구까지 비교합니다. 이 세 건은 표준 통과 수에서 제외합니다.
- `src/script.rs`와 `script/src/events/dom/bridge.rs`는 파서에서 속성 순서와 네임스페이스를 스크립트 엔진으로 전송합니다. `inline.rs`와 `src/script/tree.rs`는 일반 style 속성의 대입·제거를 화면에 반영합니다. 이름공간이 있는 동명 속성은 스타일, 이미지 요청이나 스크립트 준비를 시작하지 않습니다.
- `compare-collections.sh`는 고정된 Blink의 `HTMLCollection::UpdateIdNameCache`, `namedItem`, `SupportedPropertyNames`를 추출합니다. 3개 요소에 HTML 여부와 id, name을 각각 할당합니다. 빈 문자열과 세 이름으로 만든 32,768개 조합에서 네 가지 조회 결과와 중복을 제외한 열거 순서를 비교합니다. C++ 자료구조와 메모리 할당을 단순화했으며 `document.all`은 이 비교에 포함하지 않습니다.
- `tests/scripts/dom.rs`에서 HTMLCollection, NodeList와 두 태그 조회 메서드에 대한 WPT 문서 13개와 Window 스크립트 3개를 실행합니다. 총 128개 중 127개가 표준 기대값과 일치합니다. 나머지 하나는 HTMLCollection을 프로토타입으로 삼은 객체에서 기존 이름에 새 값을 쓰면 원래 요소를 계속 읽는 경우입니다. [Chromium의 공식 결과](https://github.com/chromium/chromium/blob/cabfd9f86d24cac5d80b14fe5922086df8517f4d/third_party/blink/web_tests/external/wpt/dom/collections/HTMLCollection-as-prototype-expected.txt)와 실패 문자열 전체를 비교합니다.
- 별도 검사로 SVG에서 대소문자가 섞인 이름, innerHTML 교체, 파서 재개, XML의 접두사와 복제, 인수 변환 중 노드 삭제를 검증합니다. `script/boa_string/src/str.rs`는 Latin-1 및 UTF-16 문자열과 Rust 문자열의 전체 코드 단위를 비교합니다. 이 수정은 Boa에 적용했습니다. V8 이식 범위에는 포함하지 않습니다.
- `script/tests/upstream/dom-classes`의 dom/nodes 원본 HTML 5개에서 1,453개 항목을 검사합니다. `Element-classlist.html`의 1,420개는 다섯 종류의 요소에서 클래스 추가·삭제·교체, 순서, 인덱스, 예외와 변경 알림을 확인합니다. 나머지 33개는 문서와 분리된 요소의 실시간 조회, 빈 문자열과 HTML 공백 외의 문자 26개를 검사합니다.
- `compare-classes.sh`는 Blink의 `IsHTMLSpace`, `IsNotHTMLSpace`, `SpaceSplitString::Data::CreateVector`, `DOMTokenList::replace` 본문을 추출합니다. UTF-16 코드 단위 65,536개를 하나씩 중복 토큰과 함께 넣고 교체 전후의 전체 목록과 반환값을 Rust와 비교합니다. C++의 문자열 저장소와 컨테이너는 표준 라이브러리로 대체하고 교체 인수는 유효한 한 글자로 제한합니다. 잘못된 인수의 예외는 원본 HTML에서 검사합니다.
- `tests/scripts/dom.rs`의 추가 검사는 고립된 서로게이트 보존, 인수 변환 중 변경, 반복 도중 바뀐 속성, 인덱스 쓰기 거부와 여러 클래스의 교집합을 다룹니다. HTML 파서가 결정한 문서 모드를 스크립트에 전달합니다. 호환 모드에서는 클래스 이름 조회 시 ASCII 대소문자를 구분하지 않으며, `classList`의 문자열은 그대로 유지합니다. 실제 HTTP 문서 세 종류에서 스크립트 실행 전후의 목록 변화를 확인합니다.
- `tests/scripts/dom.rs`는 WPT dom/nodes의 HTML 37개와 공용 보조 스크립트 4개를 사용합니다. 564개 항목에서 삽입 오류의 우선순위, 같은 노드를 여러 번 전달할 때의 순서, 조각 이동과 비우기, 형제 탐색, 실시간 자식 목록, textContent, 템플릿, Range와 변경 기록 등을 확인합니다. 이 중 143개는 MutationObserver 계열 문서 12개에 포함됩니다. dom/events의 두 문서에서는 전파 중 노드가 이동하거나 삭제되는 경우를 검사합니다. 각 원본 파일의 해시는 SHA256SUMS에 있습니다.
- `src/engine.rs`의 dynamic_subtree 테스트는 동적으로 생성된 빨간 버튼을 클릭해 다른 부모 아래로 옮깁니다. 원래 위치의 빨간색이 사라지고 새 위치에서 파란색이 되는지, 두 번째 클릭으로 삭제되는지, 각 클릭이 어느 부모에 전달되는지 검사합니다. `src/script/tree.rs`는 잘못된 자식 번호와 부모 중복, 순환 참조를 거부하는지 검사합니다.
- `tests/scripts/events.rs`는 Chromium의 WPT dom/events에서 39개 파일, 127개 항목을 검사합니다. HTML 29개는 가상 시계의 헤드리스 브라우저에서 실행합니다. JS 파일 10개는 실제 시계를 쓰는 문서별 Rust 프로세스에 원본 testharness.js와 함께 전달합니다. 생성자 검사 중 두 항목이 양수인 타임스탬프를 요구하므로 시각이 0에 고정된 가상 문서에서는 실패합니다. 각 파일의 실행 수, 실패 목록 및 하네스 상태를 모두 확인합니다. Worker 전용 환경, iframe, 섀도 DOM과 사용자 입력을 합성하는 testdriver 검사는 포함하지 않습니다.
- `compare-mutations.sh`는 Blink의 MutationObserver::observe와 MutationObserverRegistration::ShouldReceiveMutationFrom을 추출합니다. 옵션 네 개의 생략·참·거짓, 필터의 생략·빈 목록·class, childList와 subtree 설정을 조합해 972가지를 비교합니다. 유효한 조합 622개에는 대상과 하위 노드에 각각 자식 변경, 문자 변경, 클래스, ID, 이름공간이 있는 클래스 속성 변경을 적용합니다. 전달 여부와 이전 값 요청 플래그를 포함한 6,220건입니다. C++ 측은 최소한의 입력 자료형을 사용하며 스케줄링과 렌더링은 이 비교에 포함되지 않습니다.
- 문장 편집실 통합 테스트는 렌더링 결과에서 강조색과 가로 위치를 확인하고 좌표 클릭으로 강조색과 단어를 바꾼 뒤 원위치로 돌립니다. JS 테스트에서는 콜백 중 재등록과 재진입, 분리된 하위 트리, 이모지 경계, 중첩된 마크업과 템플릿을 확인합니다.
- `compare-events.sh`는 고정한 Blink의 DispatchEventAtCapturing, DispatchEventAtBubbling 및 RegisteredEventListener::ShouldFire 본문을 추출합니다. `events-reference.cc`는 노드 1~16개와 창, 대상당 리스너 4개를 제공합니다. 버블링 여부와 전파 중단 시점, 즉시 중단 여부를 조합한 총 2,496개 경로에서 노드와 단계, 리스너의 호출 순서를 비교합니다. 일반 테스트에서 제외한 compare_event_paths를 이 스크립트로 실행합니다. 전체 C++ DOM이나 페이지 렌더링은 비교하지 않습니다.
- 실제 Rust 렌더러에서 링크 안의 요소를 좌표로 클릭합니다. 상위 요소에서 한 번만 취소한 뒤 두 번째 클릭에서 이동할 주소가 복원되는지, 인라인 핸들러가 false를 반환하면 이동이 취소되는지 확인합니다.
- `compare-time.sh`는 검증된 Blink 파일에서 TimeClamper 메서드 본문을 추출해 C++20으로 컴파일합니다. time-reference.cc로 동일한 시드와 정수 시간 10만 쌍을 공급해 100µs와 5µs 해상도의 결과 20만 건을 비교합니다. 정수 최솟값과 최댓값, 부호, 100억µs 경계가 포함됩니다. 일반 테스트에서 제외되는 compare_time_clamper를 별도로 실행합니다.
- Blink media_query_evaluator_test.cc에서 화면, 뷰포트, 소수점 크기 두 그룹, 빠른 화면 갱신, CSSMediaQueries4 및 GeneralEnclosed의 7개 표 전체를 추출해 총 181개 결과를 검사합니다. g_screen_test_cases의 color 조건 두 건은 원본의 24와 현재 기본값 8에서 같은 결과가 나옵니다. 이외의 색상 깊이를 검증하지는 않습니다.
- 한 문서에서 화면 너비와 배율을 6가지로 바꾸며 Stylo 스타일시트와 matchMedia 리스너가 각각 그린 띠의 색과 이벤트 횟수를 확인합니다. 별도 테스트에서 중복 등록과 해제, 한 번만 호출하는 옵션, 객체의 handleEvent, 콜백 순서, 숨겨진 탭에서의 프레임 처리를 검사합니다.
- CSSOM View의 matchMedia.html, MediaQueryListEvent.html 및 MediaQueryList-addListener-removeListener.html에서 iframe을 사용하기 전 동기 검사 9개를 실행합니다. 원본 HTML을 저장하고 테스트할 때 첫 promise_test 이후와 iframe 생성 도우미를 제외합니다. 애니메이션 프레임 검사와 같은 원본 WPT 실행기를 사용합니다. 세 파일 전체의 통과를 의미하지 않습니다.
- `compare-media.sh`는 미디어 조건 판정 중 HandleNegativeMediaFeatureValue, CompareValue, CompareDoubleValue와 LayoutUnit의 Epsilon을 추출합니다. 26.6 고정소수점 분모와 연산자 열거형을 제공하고 동일 입력 10만 쌍에 대해 정밀도 보정 전후의 판정 총 20만 건을 비교합니다. 일반 테스트에서 제외되는 compare_media를 이 스크립트가 별도로 실행합니다.
- `compare-skia.sh`는 C++ 컴파일러를 사용합니다. 이 검사는 해시가 일치하는 헤더에서 두 함수를 추출해 임시 프로그램으로 컴파일합니다. 같은 입력 100만 쌍의 RGBA 결과를 Rust와 바이트 단위로 비교합니다.
- `compare-geometry.sh`는 해시가 확인된 C++ 파일에서 모서리와 종횡비 계산 함수를 추출합니다. `geometry-reference.cc`는 크기와 고정소수점 값 등을 전달할 최소 자료형을 제공합니다. 생성된 10만 세트에 대해 Rust의 반경 제한, 반경 증감, 종횡비 유지 확대 및 축소 결과를 비교합니다. 일반 테스트에서 제외되는 `compare_geometry`는 이 스크립트가 별도로 실행합니다. 자료형 전체와 픽셀 출력을 비교하는 검사는 아닙니다.
- `compare-numbers.sh`는 C++20 환경에서 해시가 일치하는 V8 코드와 fast_float 헤더를 사용합니다. 문자열 핸들 대신 원시 버퍼를 사용하며 Abseil의 128비트 연산은 컴파일러의 128비트 정수로 대체합니다. 생성한 ASCII 입력에 대해 V8의 1바이트 및 2바이트 버퍼 경로를 번갈아 사용합니다. DoubleToInt32, parseInt, parseFloat 및 전체 문자열 숫자 변환 각 10만 건을 비교합니다. 부동소수점은 비트 단위로 비교하되 NaN은 종류를 구분하지 않습니다. 유니코드 공백과 홀로 남은 서로게이트는 Rust 단위 테스트가 담당합니다. 이 스크립트가 일반 테스트에서 제외되는 `v8_differential`을 별도로 실행합니다.
- `compare-format.sh`는 원본 V8의 다섯 문자열 출력 함수와 DoubleToAscii, FastDtoa, BignumDtoa, FastFixedDtoa, Dragonbox를 임시 실행 파일로 컴파일합니다. 메모리 복사와 해제, 정수 변환 및 나머지 계산에 표준 함수를 사용하고 비정규수를 유지합니다. 유한한 binary64 값 10만 건에 대해 10진수, 고정 소수점, 유효 자릿수, 자릿수를 지정하거나 생략한 지수 표기, 10진수 이외의 진법 출력을 비교합니다. 총 60만 문자열을 검사하며 일반 테스트에서 제외되는 `v8_format_differential`을 실행합니다.
- 원본 mjsunit의 number-tostring 계열 스크립트 5개, to-precision.js와 unicode-string-to-number.js를 수정 없이 실행합니다. 별도 검사에서는 잘못된 수신 객체와 인수의 형 변환 순서, 음의 0과 긴 16진수의 반올림을 확인합니다. 실제 페이지의 제목과 본문에 네 메서드와 암시적 숫자 변환의 결과가 반영되는지도 검사합니다.
- 테스트가 증명하는 범위는 해당 함수와 시나리오에 한정됩니다. Chromium 전체, Web Platform Tests 전체, Test262 전체, 샌드박스 및 사이트 격리의 동등성은 검증되지 않았습니다.

## 현재 차이

읽기 스트림은 Boa의 Promise와 Rust 작업 대기열을 사용합니다. Blob은 요청에 따라 최대 64 KiB씩 나누며 Blink의 Mojo 파이프와 청크 경계를 맞추지 않습니다. 자동 할당 한도는 한 번에 64 MiB입니다. 바이트 분기는 원본 바이트 요청에 버퍼 사본을 사용하므로 원본의 모든 이전 시점과 메모리 동작이 같지는 않습니다. HTTP 응답은 별도 네트워크 스레드 4개에서 요청당 최대 4개 메시지를 대기시키며 한 번에 최대 64 KiB씩 전달합니다. 호스트는 여러 응답을 번갈아 처리합니다. JS 실행기는 읽지 않은 바이트를 본문 한도까지 보관합니다. 소비자의 읽기 속도에 맞춘 전체 전송량 조절, 문서 간 스트림 전송, 스트리밍 업로드는 미구현입니다. iframe을 제거한 뒤 다른 실행 환경의 스트림을 사용하는 검사나 Worker 환경은 검증하지 않았습니다.

WebAssembly.Memory는 한 객체당 1,024페이지(64 MiB)로 제한합니다. 공유 메모리는 이 한도 내에서 maximum만큼 미리 할당하며 같은 JS 실행 환경에서 여러 뷰가 데이터를 공유합니다. 일반 고정 버퍼는 확장할 때 새 버퍼로 복사합니다. 가변 버퍼는 maximum을 지정해야 하며 확장 후에도 같은 버퍼 객체를 유지합니다. maxByteLength에는 선언된 최댓값을 표시하되 64 MiB를 넘는 확장은 거부합니다. V8의 가상 주소 공간 관리와 여러 Worker 간 메모리 공유 및 격리 정책은 재현하지 않습니다. WebAssembly 모듈의 검증·컴파일·실행은 지원하지 않습니다.

파일 데이터는 문서 메모리에 보관하며 OS 파일 선택기, 디스크 기반 Blob 저장소와 파일 접근 권한 관리는 없습니다. 연속 읽기는 완료 시점의 진행 상태만 알리고 대용량 I/O, 읽기 동시성 제한, 주기적인 중간 알림을 재현하지 않습니다. FileReaderSync와 WebAssembly 모듈 실행은 미구현입니다. Boa의 float16 및 experimental 기능으로 Float16Array와 ArrayBuffer.transfer를 사용합니다. V8의 배열 버퍼 코드 전체를 이식하지 않았습니다.

메시지 포트는 같은 문서의 큐를 사용합니다. `crossOriginIsolated`는 false이며 공유 버퍼 복제를 거부합니다. 브라우저 프로세스 간 전송, 별도 스레드와 V8의 직렬화 바이트 형식은 구현하지 않았습니다. Error의 스택 문자열은 Boa에서 가져옵니다. 직렬화 중 재진입하는 사용자 함수의 모든 예외 순서, 크기 변경에 따라 도중에 유효성을 잃는 뷰의 동작은 검증하지 않았습니다. HTMLSelectElement는 단순한 옵션 순회를 지원하며 전체 폼 동작은 지원하지 않습니다.

파서가 멈출 때마다 script, style, link를 포함한 요소의 연결 상태를 비교합니다. 한 번에 새 속성과 전체 텍스트 등을 4 MB 예산 안에서 처리합니다. 속성이나 텍스트가 제한을 초과하거나 실행 프로세스가 중단되면 해당 문서의 스크립트 처리를 중지합니다. JS가 사용하는 노드와 이벤트 대상은 부모 정보를 공유합니다. 문서로 보내는 응답은 한 번에 16 MiB 이내이며, 렌더러는 누적 16,384개 요소와 512단계 깊이까지 허용합니다. 요소는 분리한 뒤에도 문서가 닫힐 때까지 보존합니다. 문자와 주석은 부모별로 순서를 보존해 전송합니다. 변경된 부모에서 기존 자식을 분리한 뒤 새 순서로 다시 연결합니다. 최상위 HTML 요소의 교체는 차단합니다. 전체 XML DOM, 사용자 정의 요소 반응, 모든 Range 경계 보정, 모든 Web IDL 바인딩 및 실시간 컬렉션의 모든 속성 동작은 구현하지 않았습니다.

MutationObserver는 스크립트 변경과 파서가 JS 트리에 전달한 삽입을 관찰합니다. 파서가 잘못된 마크업을 복구하면서 기존 노드를 재배치하는 경우에는 변경 기록의 순서나 개수가 다를 수 있습니다. slotchange는 관찰자 콜백이 끝난 뒤 전달합니다. 사용자 정의 요소 반응은 지원하지 않습니다. 파서는 HTML 조각을 부모 요소의 문맥에서 읽습니다. DOMParser가 만든 분리 문서는 전체 브라우징 컨텍스트가 없으며 외부 리소스와 스크립트를 실행하지 않습니다. XML의 네임스페이스가 있는 속성과 CDATA 보존, 속성 이름에 포함된 고립 서로게이트, 특수 컬렉션의 이름 처리, CSS 선택자 문법과 오류 처리에는 차이가 있습니다. 네임스페이스가 다른 문서 사이에서 노드 이동과 직렬화, SVG 전체 렌더링 일치는 검증하지 못했습니다. 인라인 스타일은 일부 선언만 JS 속성으로 읽을 수 있습니다. CSSStyleDeclaration의 우선순위와 직렬화, 개별 속성 대입을 style 속성 값에 반영하는 처리는 완성되지 않았습니다. Trusted Types 검사도 구현하지 않았습니다. 클래스와 태그 조회는 접근할 때마다 하위 트리를 순회하며 Blink의 캐시 및 무효화 최적화는 구현하지 않았습니다. 호환 모드의 CSS 레이아웃 일치도 검증하지 못했습니다. Range는 Selection, 기하 정보, 모든 문서 경계와 예외 조건을 지원하지 않습니다.

0.14에서 실패하던 `MutationObserver-document.html`의 4개 항목은 기본 검사에 포함했습니다. 다음 차이는 통과 수에 포함하지 않았습니다. 아래 경로는 Chromium의 `third_party/blink/web_tests/external/wpt/` 기준입니다.

| 문서 | 확인된 차이 |
|---|---|
| dom/nodes/Node-isConnected.html, dom/nodes/Node-parentNode.html | iframe 문서와 제거된 프레임의 수명 |

별도로 살펴본 concurrent-failed-imports.html은 공용 서버 로직과 Fetch API가 필요해 이 검사에 포함하지 않았습니다. 동시 실패 요청의 병합과 재시도 순서는 검증하지 못했습니다.

Boa가 공개하지 않는 모듈 요청 목록과 가져오기 및 내보내기 이름을 얻기 위해 임시 스코프에서 한 번 더 파싱합니다. Rust에서 그래프를 검사한 뒤 Boa가 최종 연결과 실행을 담당합니다. 동일 모듈 안에서 오류가 여러 개일 때의 진단 순서, 모든 구문 오류 메시지 및 스택 추적의 일치는 검증하지 않았습니다.

일반 스크립트의 교차 출처 no-cors 응답은 JavaScript MIME 유형을 요구합니다. Chromium의 ORB 전체 판정을 구현하지 않아 일부 파일을 더 엄격하게 거부합니다. 무결성 정보가 있는 요청은 불투명 응답이 될 목적지로 보내지 않습니다. 오류 정보 제한은 파싱과 직접 실행 및 소스 위치가 보존된 콜백에 적용합니다. CSS 선택자 문법 검사와 매칭도 일부만 지원합니다.

모듈 스크립트는 Boa의 모듈 실행기를 사용합니다. 외부 JS와 JSON 모듈은 Fetch와 같은 호스트 제한과 CORS 응답 검사를 적용합니다. 모듈 하나의 요청에 리디렉션을 최대 20회 허용하며 전체 요청의 제한 시간은 14초입니다. 리디렉션은 문서별 모듈 요청 횟수에 따로 더하지 않습니다. 교차 출처 모듈에는 탐색 쿠키를 전달하지 않습니다. 일반 스크립트도 같은 호스트 범위와 리디렉션 제한을 따릅니다. 동적 외부 일반 스크립트는 파서가 요청하는 일반 스크립트와 문서당 16회 한도를 공유합니다. 모듈은 문서당 32회까지 요청합니다. 파일 접근은 허용하지 않습니다. 응답을 기다리는 동안 다른 탭은 계속 동작하지만 같은 문서의 JS 호출은 대기합니다. 이때 클릭은 보류하지 않고 무시합니다. 실제 Chromium의 모듈 병렬 로딩, async 실행 순서, 타이머와 최상위 await의 상호 작용, 모든 호스트에 대한 CORS와 쿠키 처리, CSP, CSS와 WebAssembly 모듈은 재현하지 못했습니다. HTMLScriptElement.supports는 classic, module, importmap에 참을 반환합니다.

import-maps에서 추가로 살펴본 `multiple-import-maps/already-resolved-dropped.html`은 기존 주소로 요청하지만 동적 가져오기가 너무 일찍 실행돼 기록 순서가 다릅니다. `resolution-consistency-in-module-tree*.html`에서 지연 응답 중 타이머로 맵을 등록하는 흐름은 구현하지 못했습니다. worker, iframe, 이미지 로드 이벤트, modulepreload에 의존하는 문서와 전체 dynamic-integrity 및 nonimport-integrity 문서는 통과 수에서 제외했습니다.

import map의 integrity 항목은 리디렉션 전 요청 URL로 찾고 최종 응답의 바이트를 검증합니다. 명시적인 스크립트 속성이 있는 경우 빈 문자열도 해당 속성을 우선합니다. 문서 모듈 캐시에서 재사용하는 레코드의 응답 바이트를 다시 검증하지 않습니다. 현재는 Ed25519 서명이나 지원하는 해시가 없는 비어 있지 않은 메타데이터를 거부합니다. 알 수 없는 무결성 메타데이터를 무시하는 Chromium과 동작이 다를 수 있습니다. FormData를 HTML 폼에서 초기화하는 기능과 multipart 전송은 지원하지 않습니다. 객체 URL, 모든 URL 파싱 경계 사례 및 문서 간 base URL 상속은 지원하거나 검증하지 않았습니다.

일반 스크립트의 실행 오류에는 Boa가 보존한 안쪽 JS 프레임의 소스 위치와 인라인 스크립트의 시작 줄을 사용합니다. 구문 오류에는 코드가 한 줄에만 있으면 파서의 줄 번호를 사용합니다. 위치를 모를 때는 0을 반환합니다. 여러 줄의 구문 오류, HTML 안에서 시작하는 첫 줄의 열 오프셋, 동적으로 생성한 함수, 의존 모듈 실행 오류와 Promise 거부 처리에는 차이가 남아 있습니다. 임의 객체의 오류 메시지를 만들 때 사용자 정의 getter와 toString을 호출하지 않습니다. V8과의 모든 메시지 문구 일치, 중첩 예외의 콘솔 전달과 다른 창으로 오류를 전달하는 동작은 검증하지 못했습니다.

iframe, 일부 특수 이벤트 클래스, 포인터와 키보드 입력, AbortSignal.any 및 timeout, EventTarget.when은 지원하지 않습니다. DOM API가 만드는 예외에는 Blink의 기본 메시지를 사용합니다. 잘못된 태그 이름과 이유 없는 중단에는 별도 메시지를 적용합니다. 다른 메서드의 상세 문구와 V8의 스택 형식은 아직 재현하지 않았습니다. 스택에는 최대 10개의 JS 프레임을 기록합니다. 실제 사용자 클릭과 스크립트로 발생한 클릭의 isTrusted 값을 구별합니다. 스크립트에서 호출한 click은 브라우저의 탐색 동작까지 실행하지 않습니다. 기본 passive 정책은 반영하지 않습니다.

공용 blink-media 모듈은 HTML 이미지 선택과 JS에 사용합니다. CSS 스타일시트의 미디어 조건은 별도 Stylo 구현이 처리합니다. 모든 CSS 단위와 사용자 정의 미디어, 복잡한 계산식의 직렬화 및 브라우저별 기능을 지원하지 않습니다. 현재 화면을 마우스 입력, 밝은 색상 테마, sRGB 및 채널당 8비트로 가정합니다. 실제 모니터 대신 문서 뷰포트를 기기 크기의 근사값으로 씁니다. 브라우저 자체의 시작 화면 테마는 웹 콘텐츠의 prefers-color-scheme에 연결되지 않습니다.

미디어 쿼리 객체는 JS 환경마다 관리합니다. 리스너가 있으면 등록 순서와 별개로 객체 생성 순서대로 변경을 알립니다. 프레임 하나에 여러 변경이 있으면 대상별로 알림을 하나만 예약합니다. MediaQueryList와 MediaQueryListEvent의 EventTarget 및 Event 상속, 미디어 쿼리 리스너의 신호 해제와 iframe 변경 처리는 남아 있습니다. 창의 resize는 실제 화면 크기 변경을 문서에 적용한 다음 프레임에 전달합니다.

창에서 문서마다 별도 JS 프로세스가 타이머와 프레임 콜백을 관리합니다. 한 번에 타이머 콜백 64개 또는 약 4ms까지 처리하고, 한 프레임의 콜백을 실행한 직후에는 브라우저에 제어를 돌려줍니다. 개별 콜백이나 한 프레임의 실행 목록을 도중에 중단하지 않습니다. 탭을 전환하면 비활성 탭의 프레임만 보류합니다. 창 최소화와 가림 상태, 백그라운드 타이머 제한, 절전 상태와 입력 우선순위는 반영하지 않습니다. 문자열 타이머에는 CSP와 Trusted Types 정책을 적용하지 않습니다.

프레임 간격은 Viz의 기본값 16,666µs로 고정합니다. 실제 디스플레이와의 동기화, 내부 콜백 큐, 비디오 콜백과 전체 애니메이션 생명주기는 구현하지 않았습니다. JS 환경을 만든 시각을 기준으로 프레임 시각과 performance.now에 문서별 100µs 보정을 적용합니다. 독립된 프로세스에서 무작위 시드를 설정하므로 같은 가상 시각에서도 표시값이 한 단계 달라질 수 있습니다. 5µs 경로는 비교 검사에서만 사용합니다. document.timeline.currentTime은 프레임 콜백 실행 때만 갱신합니다. 오류 이벤트의 소스 위치, 취소와 전파 방식은 제한적입니다.

헤드리스에서는 가상 시간에 맞춰 Date와 performance.now를 함께 진행합니다. 문서 로드 중에는 가상 시간을 멈추고, 로딩을 기다린 뒤 타이머나 프레임의 다음 실행 시점으로 이동합니다. 두 시점이 같으면 프레임을 먼저 실행합니다. Chromium의 가상 시간 제어와 네트워크 연동 전체를 재현하지 못합니다. 단일 출력에서 타이머 실행과 프레임 갱신은 합계 4,096회까지 허용하고 문서별 CPU와 메모리 제한도 적용합니다.

자바스크립트 리터럴 파싱과 객체의 원시값 변환, Number 생성자의 호출 처리는 Boa에 남아 있습니다. boa_string 0.22.0을 저장소에 포함해 JsStr::to_number와 f64의 JsString 변환에 공용 chromium-number 모듈을 연결했습니다. 문자열 입력은 접두사 허용 여부에 따라 구분하고 십진수는 이식한 Strtod로 변환합니다. V8의 fast_float, Grisu와 Dragonbox 최적화는 이식하지 않았습니다. 최단 표기는 BignumDtoa의 경계 판정을 사용하고 자릿수 지정 시 한 번의 정수 나눗셈으로 반올림합니다. 고정 소수점은 20자리까지 u128로 처리합니다. 더 큰 정수 계산에는 num-bigint를 사용합니다. 지역별 숫자 서식과 QNaN 비트 패턴, JIT 최적화, GC 동작과 성능은 비교하지 않았습니다.

HTML 토큰화는 html5ever에 의존합니다. 다운로드와 디코딩이 끝난 문자열에서 토크나이저를 멈추고 재개합니다. 네트워크 청크 단위 파싱, document.write의 재진입, 스타일시트가 스크립트 실행을 막는 모든 조건과 추측 로딩은 구현하지 않았습니다. 문자 인코딩을 지정하지 않으면 유효한 UTF-8을 우선하고 나머지는 Windows-1252로 처리합니다. 언어와 지역에 따른 자동 감지는 지원하지 않습니다. 창의 load 이벤트는 스크립트 큐와 선택한 이미지의 응답, 렌더러가 추적하는 주요 리소스를 기다립니다. CSS와 동적으로 추가되는 리소스의 완료 순서는 Chromium과 다를 수 있습니다.

반응형 이미지는 화면 너비와 높이, 방향, 해상도 및 일부 미디어 조건만 지원합니다. `sizes="auto"`는 지연 로드 표시가 있는 이미지의 명시된 너비 또는 300픽셀을 사용합니다. 실제 지연 로딩과 CSS 레이아웃 결과를 이용한 자동 너비 계산은 남아 있습니다. 고밀도 후보 재사용은 현재 문서에서 응답을 받은 이미지와 data URL에 한정합니다. Content-DPR 응답 헤더와 이미지 형식별 지원 범위, SVG 배율의 레이아웃 반영에는 차이가 있습니다. 0.5.0에서 예제의 SVG 모서리가 사각형으로 그려지던 문제는 0.6.0에서 수정했습니다. 현재 그리기는 타원형 모서리를 지원합니다. 비정형 corner-shape, 소수점 위치에서의 픽셀 정렬, 과도한 안쪽 반경의 처리, SVG 자동 레이아웃과 안티앨리어싱은 Blink와 다를 수 있습니다.

### 폼 유효성 검사

`validity`는 동일한 객체에서 현재 값과 속성을 다시 읽습니다. 비활성 요소에 사용자 지정 오류가 남아도 `checkValidity()`는 성공하고 `validationMessage`는 비어 있습니다. 필수 select의 첫 안내 옵션을 고르면 오류가 나며, 첫 항목이 optgroup 또는 hr이면 그 뒤의 빈 옵션을 선택할 수 있습니다. 폼 검사는 처음에 소유한 컨트롤 목록을 복사하고 각 invalid 이벤트 전후에 소유자를 다시 확인합니다. 검사 중 제거한 요소는 실패 수에 포함하지 않습니다.

숫자와 날짜 검사는 Rust `time`과 부동소수점 연산을 사용합니다. 큰 연도, 소수 정밀도와 입력값의 표준화는 Blink와 차이가 날 수 있습니다. 정규식은 Boa와 같은 `regress`를 사용합니다. 모든 유니코드 패턴, 국제화된 이메일, 현지화된 오류 문구는 검증하지 않았습니다. `tooLong`, `tooShort`, `badInput`은 현재 스크립트로 설정한 값만 다루며 사용자가 편집하는 동안의 상태는 구현하지 않았습니다. 실제 파일 선택, range 슬라이더, 입력 유형 변경 시의 값 전환, 라디오 그룹의 모든 속성 변경 경로, 사용자 지정 폼 요소, HTMLFormControlsCollection의 이름 기반 조회도 남아 있습니다.

`reportValidity()`는 검사 결과와 invalid 이벤트까지 처리합니다. 오류 팝업, 포커스 이동, 키보드 탐색은 미완성입니다. `requestSubmit()`은 검사 또는 검사 생략 후 취소 가능한 `SubmitEvent`의 `submitter`에 제출 버튼을 전달합니다. 폼 초기화는 선택, 입력값과 체크 상태 일부에 적용됩니다. select의 숫자 인덱스는 별도의 프로토타입 객체에서 처리해 직접 소유한 속성의 열거와 프로토타입 조회 결과가 Blink와 다릅니다. 목록은 접근할 때마다 현재 트리를 순회하며 큰 목록의 일괄 삭제 성능은 일치하지 않습니다. 스크립트를 실행하지 않은 문서의 기본 선택 스타일과 복잡한 CSS 선택자는 추가 검증이 필요합니다. 회전한 장식이 부모의 표시 영역 밖에서도 클릭을 받는 경우가 있어 판화 예제에서는 장식에 `pointer-events: none`을 지정했습니다.

### 폼 데이터와 제출

`new FormData(form, submitter)`는 문서 순서로 항목을 만듭니다. 폼 밖에서 `form` 속성으로 연결한 요소와 첫 legend의 예외를 반영합니다. 비활성 요소, datalist 안의 요소, 체크하지 않은 항목, 선택하지 않았거나 비활성인 옵션은 제외합니다. 같은 이름의 여러 값, 빈 파일, 숨겨진 `_charset_`, `dirname`을 처리합니다. `formdata` 이벤트가 끝나면 항목 목록을 복사하며 개별 File 객체의 동일성을 유지합니다. 이벤트 처리 중 같은 폼의 항목을 다시 만들면 `InvalidStateError`가 발생합니다.

스크립트 실행기가 연결된 창에서 사용자가 버튼을 누르거나 Enter로 제출하면 유효성 검사와 취소 가능한 `submit` 이벤트를 거칩니다. 제출 버튼의 `formaction`과 `formmethod`를 반영하고 `formdata` 처리 후의 항목으로 HTTP(S) GET 주소를 만듭니다. 실행기가 없는 경우에는 기존 Blitz의 GET 경로를 사용합니다. 스크립트에서 직접 호출한 `requestSubmit()`, `submit()`, `click()`은 이벤트 처리 후 페이지를 이동하지 않습니다. `submit()`은 검사와 submit 이벤트를 생략합니다. 폼의 기본 POST 탐색, 다른 창이나 프레임을 대상으로 하는 제출, 이미지 버튼의 실제 클릭 좌표, textarea의 강제 줄바꿈, 파일 선택기는 미구현입니다. 별도로 `fetch`에 FormData를 넘기는 multipart POST는 로컬 서버에서 한글, 줄바꿈과 중복 항목의 전송을 검사합니다.

`dom-form-data`의 WPT 원본 19개에서 98건, `SubmitEvent.window.js`에서 7건이 통과합니다. 0.68.0에서 실패했던 분리된 섀도 트리의 라디오 그룹과 제출 후 submitter 보존도 포함됩니다.

### 섀도 DOM과 슬롯

`attachShadow()`와 선언형 `template shadowrootmode`를 처리합니다. `innerHTML`에 넣은 템플릿은 자동으로 루트를 만들지 않습니다. `setHTMLUnsafe()`의 HTML 조각 파싱은 선언형 루트를 허용합니다. 같은 모드로 다시 연결하면 기존 선언형 루트를 한 번 비워 재사용할 수 있습니다. `clonable`을 지정한 호스트를 얕게 복제해도 루트 내부는 깊게 복제합니다.

검색과 폼 소유자 판정은 각 트리의 경계를 지킵니다. `isConnected`와 문서 간 이동은 호스트 연결도 따라갑니다. 포커스, 이벤트 대상 및 마우스의 `relatedTarget`은 관찰 위치에 맞춰 조정합니다. 이벤트 전달 전에 경로를 계산하므로 콜백이 요소를 옮겨도 경로가 유지됩니다. 외부에서 `composedPath()`를 읽으면 닫힌 루트 내부를 숨깁니다.

이름에 따른 첫 슬롯 배정, 수동 `assign()`, `assignedNodes()`, `assignedElements()`, 중첩 슬롯과 대체 콘텐츠 펼치기를 지원합니다. 변경 알림은 MutationObserver와 같은 마이크로태스크에 모아 슬롯별로 한 번씩 보냅니다. `dom-shadow`에서 원본 HTML 28개와 도우미 3개를 사용한 528건이 통과합니다. 별도로 살펴본 `dom/nodes/Node-isConnected.html`에서는 일반 노드 검사가 통과했고 iframe 검사는 하위 문서가 없어 실패했습니다.

#### 슬롯 배치와 스타일 적용

`script/src/events/dom/bridge.rs`는 호스트의 원래 자식 목록과 섀도 루트의 자식 목록을 구분해서 보냅니다. `src/script/tree.rs`는 부모 중복과 순환을 확인하고 슬롯에 배정된 자식을 순서대로 배치합니다. 배정된 노드가 없으면 대체 자식을 유지합니다. 렌더러를 변경하기 전에 완성된 트리의 깊이와 참조도 다시 검사합니다. JavaScript를 비활성화한 경우 `src/script/declarative.rs`에서 HTML 파서의 문서 조각을 직접 읽어 이름별로 첫 슬롯에 배정합니다.

Blink의 `css/resolver/scoped_style_resolver.cc`, `css/resolver/style_resolver.cc`, `css/selector_checker.cc`, `css/style_engine.cc`를 참조했습니다. 실제 규칙 매칭과 우선순위 계산에는 Rust Stylo를 사용합니다. 루트별 인라인 스타일, `:host`, `::slotted()`, 중첩 루트, 미디어 조건, 클릭 후 슬롯 이동과 스타일 교체를 픽셀로 확인합니다.

`src/engine.rs`의 `shadow_slot_fallback_wpt_pixels`는 `script/tests/upstream/dom-shadow-paint`에 보관한 Chromium WPT `slot-fallback-content-001`부터 `008`까지를 각 기준 HTML과 같은 환경에서 렌더링합니다. 600 × 400 픽셀의 RGBA 값이 8쌍 모두 일치했습니다. 기준 HTML도 이 엔진으로 렌더링하므로 Chromium과의 전체 화면 일치를 보장하지 않습니다. 0.71.0에서 `getBoundingClientRect()`와 `insertAdjacentHTML()`을 추가한 뒤 `imperative-slot-layout-invalidation-001`과 `manual-slot-assignment-no-wrong-unassign`도 각각 기준 HTML과 일치했습니다. 이 두 쌍을 포함해 10쌍을 계속 검사합니다.

슬롯이 다른 형제 사이의 선택자 매칭과 암시적 `@scope`에는 제약이 있습니다. `styleSheets`는 연결된 인라인 style 요소의 목록과 소유자를 제공합니다. 루트별 외부 스타일시트와 `@import`, `adoptedStyleSheets`, 전체 CSSOM은 남아 있습니다. 포커스 위임 동작, 사용자 정의 요소 레지스트리, 참조 대상 지정, 전체 HTML 파서의 삽입 시점과 스크립트 실행 순서도 완성되지 않았습니다. 슬롯 변경 전후에 트리를 순회하므로 큰 트리에서 Blink와 성능 차이가 날 수 있습니다.

### 위치 계산과 인접 삽입

`script/src/events/dom/geometry.rs`에서 `DOMRectReadOnly`와 `DOMRect`의 생성, `fromRect()`, 경계와 `toJSON()`을 구현했습니다. `DOMRectList`의 항목은 측정 시점의 값입니다. 이후 화면 배치가 바뀌어도 이미 반환한 목록이나 좌표는 바뀌지 않습니다.

| Chromium 156.0.8078.159 원본 | Rust 구현과 확인 범위 |
| --- | --- |
| `dom/element.cc`의 `GetBoundingClientRect`, `getClientRects`와 `html/html_element.cc` | `src/script/geometry.rs`에서 배치를 갱신한 뒤 요소 경계와 줄별 사각형을 읽습니다. 상위 요소의 2차원 변환을 합성하고, 위치 기준 요소와 테두리·스크롤 영역의 크기를 계산합니다. |
| `dom/range.cc`의 `GetBorderAndTextQuads`, `layout/inline/offset_mapping.cc`, `layout/layout_text.cc` | `script/src/events/dom/range.rs`가 범위에 포함된 바깥 요소와 텍스트를 문서 순서로 모읍니다. 렌더러는 UTF-16 위치를 UTF-8 바이트 위치로 바꾸고, 공백 처리 후의 Parley 글자 배치에서 선택 영역과 커서 위치를 얻습니다. |
| `dom/element.cc`의 `ContextNodeForInsertion`, `InsertAdjacentHTMLInternal`, `InsertAdjacent` | `script/src/events/dom/parser.rs`가 위치에 맞는 파싱 문맥을 선택합니다. `edit::splice`로 기존 자식을 유지하면서 노드들을 삽입합니다. 부모가 없을 때의 반환값이나 예외는 메서드에 따라 다릅니다. |

레이아웃을 읽을 때 글꼴과 DOM의 변경을 동기적으로 반영합니다. `script/src/events/dom/fonts/layout.rs`에서 같은 실행 단계의 요청 내용이 같으면 결과를 재사용합니다. 조회를 위해 페이지의 사용자 정의 스타일 접근자를 실행하지 않습니다. 한 번의 스크립트 처리에서 렌더러로 보낼 수 있는 배치 조회는 글꼴 요청과 합해 128회입니다. 범위 항목과 반환할 사각형은 각각 16,384개로 제한합니다.

`tests/scripts/dom.rs`는 `cssom-geometry`의 원본 HTML 16개에서 108건, `dom-adjacent`와 `parsing-adjacent` 6개에서 68건을 검사합니다. 모두 통과했습니다. 로컬 파일 실행 시 테스트 도우미와 `/fonts/ahem.css` 요청은 각각 고정한 WPT 도우미와 Ahem.ttf로 대체합니다. 별도로 `src/engine.rs`에서 한글과 이모지 범위, 슬롯 배정 변경, 숨기거나 분리한 요소, 중첩 변환, 사각형 객체의 변경과 읽기 전용 속성을 검사합니다.

추가로 확인한 `cssom-getBoundingClientRect-003.html`의 SVG tspan 두 항목은 좌표가 일치하지 않습니다. `offsetParent_element_test.html`과 `scrollWidthHeight-negative-margin-001.html`은 0.72.0에서 하네스와 검사 6건이 모두 통과해 아래 CSS 선언 집계에 포함했습니다. 3차원 변환, 세로쓰기, 중첩 스크롤, 빈 인라인과 복잡한 양방향 텍스트, SVG 및 하위 문서의 모든 좌표를 검증하지 않았습니다. 일반 CSSOM과 Trusted Types도 완성되지 않았습니다.

### CSS 선언과 계산된 스타일

| Chromium 156.0.8078.159 원본 | Rust 구현과 확인 범위 |
| --- | --- |
| `css/css_style_declaration.cc`의 `HasWebkitPrefix`, `ParseCSSPropertyID` | `script/src/events/dom/cssom.rs`가 JavaScript 프로퍼티를 CSS 이름으로 변환합니다. `cssFloat`는 별도 처리합니다. 사용할 수 있는 속성은 렌더러의 Stylo 지원 목록으로 정합니다. |
| `css/abstract_property_set_css_style_declaration.cc`, `css/css_property_value_set.cc`, `css/inline_css_style_declaration.cc` | `src/script/cssom.rs`에서 Stylo로 스타일 선언을 파싱하고 우선순위와 단축 속성을 처리합니다. 수정된 선언을 `style` 속성에 기록하므로 MutationObserver와 렌더러가 같은 값을 받습니다. |
| `frame/local_dom_window.cc`, `css/css_computed_style_declaration.cc` | `getComputedStyle()`은 요소와 대상 의사 요소를 기억합니다. 읽을 때마다 DOM과 레이아웃을 동기화하고 렌더러에서 값을 읽습니다. 반복문에서는 직전에 읽은 속성 이름 목록을 재사용합니다. DOM이 바뀌거나 다음 실행 요청이 오면 목록을 버립니다. |
| `dom/selector_query.cc`, `css/selector_checker.cc`, `html/html_anchor_element.cc` | `script/src/events/dom/mod.rs`가 자식, 자손, 인접 형제와 일반 형제 관계를 오른쪽부터 검사합니다. `src/script/tree.rs`가 링크와 이미지 맵의 영역에서 바뀐 `href`를 반영합니다. |

`tests/scripts/dom.rs`의 `cssom_declaration_wpt`는 고정한 원본 HTML 61개에서 283건을 검사합니다. 인덱스와 반복 순서, 사용자 정의 속성, 선언 직렬화, 우선순위 변경, DOM 수정 후 재계산과 표시 상자가 없는 경우의 너비 등을 확인합니다. `src/engine.rs`에서는 클릭 전후에 같은 객체로 읽은 값과 실제로 그린 색을 대조합니다. 표지 예제에서 잘린 장식이 버튼 클릭을 가로채던 문제도 검사합니다.

0.72.0의 이 집계는 탐색한 WPT 91개 파일 가운데 전체 항목이 통과한 파일에 한정됩니다. 28개는 일부 단언이 실패하거나 실행이 중단됐습니다. 예를 들어 `style-cssText-mutations.html`의 스타일시트 규칙 편집, `getComputedStyle-pseudo.html`의 생성되지 않은 의사 요소, 하위 문서와 섀도 호스트, 상대 URL 갱신이 남아 있습니다. 위치 속성 테스트 중에는 모듈 의존성을 읽지 못한 경우도 있습니다. 외부 도우미가 필요한 `computed-style-001.html`, `computed-style-005.html` 두 파일은 실행하지 않았습니다. 선택자 전체 문법, 동적 스타일시트의 전체 규칙 트리, 경계가 둥근 요소의 클릭 판정, Chromium과의 모든 속성값 일치도 검증하지 않았습니다.

### 스타일시트 규칙과 공유

| Chromium 156.0.8078.159 원본 | Rust 구현과 확인 범위 |
| --- | --- |
| `css/css_style_sheet.cc`의 `insertRule`, `deleteRule`, `addRule`, `replace`, `replaceSync` | `script/src/events/dom/sheets/rules.rs`에서 인수와 인덱스를 확인합니다. `src/script/cssom/rules.rs`에서 Stylo로 규칙을 파싱합니다. 생성자로 만든 시트에서만 전체 교체를 허용합니다. Blink와 같이 동기적으로 파싱하고 `replace()`는 Promise를 반환합니다. |
| `css/css_rule_list.h`, `css/css_style_rule.cc`, `css/css_grouping_rule.cc` | 같은 시트의 `cssRules` 목록을 보관한 뒤에 삽입하거나 교체해도 현재 규칙을 읽을 수 있습니다. 삭제한 규칙과 교체 전 규칙은 부모에서 분리합니다. `@media`와 `@supports` 내부의 규칙, 선택자와 중첩 선언을 읽고 수정합니다. |
| `css/media_list.cc`, `css/css_media_rule.cc` | `script/src/events/dom/sheets/rules/media.rs`는 `media/src/query.rs`로 조건을 정규화합니다. 하나의 쿼리를 추가할 때 중복을 확인하고 삭제할 때 일치하는 모든 쿼리를 제거합니다. |
| `dom/document_or_shadow_root.idl`, `dom/tree_scope.cc`, `css/style_engine.cc` | `script/src/events/dom/sheets/adoption.rs`에서 문서와 섀도 루트별로 `adoptedStyleSheets` 배열을 유지합니다. `src/script/tree.rs`와 `vendor/blitz-dom/src/document.rs`에서 기존 스타일시트 다음에 배열 순서대로 적용합니다. 한 시트를 여러 위치에 넣을 수 있습니다. |

CSS 규칙을 수정해도 원래 style 요소의 DOM 텍스트와 MutationObserver 기록은 바뀌지 않습니다. 반대로 DOM에서 해당 텍스트를 교체하면 새 시트를 생성합니다. 스크립트 실행기는 렌더러에 보낼 때만 style 요소의 텍스트를 편집한 규칙으로 바꿉니다. 배열을 읽을 때 페이지가 등록한 접근자는 실행하지 않습니다.

`tests/scripts/dom.rs`에서 원본 WPT `cssom-rules` 43개 파일의 167건과 `cssom-serialization` 2개 파일의 17건이 통과했습니다. `style-cssText-mutations.html`, `cssstyledeclaration-all-shorthand.html`, `cssstyledeclaration-mutability.html`, `cssstyledeclaration-nested.html`은 이전 단계에서 실패했던 파일입니다. `src/engine.rs`는 규칙의 분리, 공유한 시트의 변경과 제거, 미디어 조건이 바뀐 뒤의 계산값과 픽셀을 확인합니다. 포스터 예제는 420px과 840px에서 각각 두 섀도 루트의 색을 확인하고 처음 색을 다시 선택한 뒤 화면 전체를 비교합니다.

이번에 살펴본 87개 WPT 파일 중 63개에서 232건이 모두 통과했습니다. 위 집계 184건은 기존 18개 파일의 48건을 제외한 수입니다. 나머지 24개 파일에는 일부 실패나 시간 초과가 있었습니다. 외부 링크와 `@import`의 규칙 접근 및 출처 제한, 프레임 간 시트 이동, 생성자 `baseURL`, 키프레임과 글꼴 서술자 편집, 일부 선택자 및 배열 속성 정의 동작이 남았습니다. 스크립트의 규칙 파싱 경로에서는 외부 스타일시트 로더를 사용하지 않습니다. 배열당 최대 4,096개 시트를 허용하며 규칙 파싱에도 깊이와 크기 제한이 있습니다.

### CSS 키프레임과 시간

| 고정한 Blink 원본 | Rust 구현과 검사 범위 |
| --- | --- |
| `css/css_keyframes_rule.cc`, `css/style_rule_keyframe.cc` | `script/src/events/dom/sheets/rules/keyframes.rs`가 역순으로 마지막 일치 항목을 찾습니다. 선택자 목록의 순서를 보존하고 같은 규칙의 인덱스와 `cssRules`에서 같은 객체를 반환합니다. |
| `css/css_keyframe_rule.cc`, `css/parser/css_parser_impl.cc`, `css/css_namespace_rule.cc` | `src/script/cssom/rules.rs`에서 Stylo로 키프레임과 선택자를 파싱합니다. 실행기의 `sheets/rules.rs`가 `keyText`, `style`, `prefix`와 `namespaceURI`를 노출합니다. |
| `animation/animation_clock.cc`, `animation/document_timeline.cc`, `page/page_animator.cc` | `src/browser.rs`와 `src/engine.rs`가 보이는 탭의 단조 시간으로 다음 프레임을 예약합니다. 가상 시간 모드에서는 `script/src/timers/mod.rs`에서 받은 시각으로 레이아웃을 갱신하고 `src/main.rs`가 최종 캡처 시각까지 진행합니다. |
| `animation/css/css_animations.cc`, `animation/keyframe_effect_model.cc` | 효과 계산과 보간에는 Stylo와 Blitz를 사용합니다. 실행 중인 규칙의 선언 편집, 일시정지, 여러 효과, 마지막 효과 제거, 탭 전환을 검사합니다. Blink의 전체 합성기와 타임라인 구현은 아직 이식하지 않았습니다. |

`tests/scripts/dom.rs`의 `animation_keyframes_wpt`는 원본 HTML 15개에서 52건을 검사합니다. 고정한 Blink 소스는 이름에 `SerializeIdentifier`를 호출합니다. Rust 구현은 `CSSKeyframesRule.html`의 기대값에 맞춰 `initial`, `none` 같은 예약어를 따옴표로 감쌉니다. `revert-rule-keyframes-dynamic.html`에서 일반 속성 및 사용자 지정 속성의 기저값이 바뀔 때 보간 결과가 달라지는지 확인합니다. 추가로 실행한 `CSSCounterStyleRule.html`과 `CSSRule-type.html`은 일부 규칙 인터페이스가 없어 통과하지 못했습니다. 외부 도우미가 필요한 13개 파일은 이 집계에서 제외했습니다.

0.74.0의 화면 비교 후보 12쌍 중 지연 시간 변경·상속·큰 음수와 가상 요소 변경 4쌍을 `tests/scripts/bitmap.rs`에 넣었습니다. 원본 테스트와 원본 기준 문서를 각각 이 브라우저에서 렌더링해 RGBA 전체를 비교합니다. 당시 나머지 8쌍은 시작·종료 이벤트, 섀도 트리와 `::part`의 이름 범위, SVG `use` 등에서 차이가 남습니다. Chromium 실행 파일로 그린 결과와의 픽셀 일치는 검증하지 않았습니다.

가상 시간으로 1초짜리 선형 애니메이션을 250ms마다 검사합니다. 같은 시점에 스크립트가 읽은 계산값·좌표와 실제 픽셀을 비교하고, 스크립트를 끈 경우에도 같은 값을 확인합니다. 스크립트 실행기와 브라우저는 레이아웃 요청이나 작업 결과를 주고받을 때 시간을 동기화합니다. 여러 콜백이 중간 측정 없이 한 번에 처리되면 각 콜백 직후의 스타일 변화와 전환 시점까지 재현하지는 못합니다.

### 애니메이션과 전환 이벤트

| 고정한 Blink 원본 | Rust 구현과 검사 범위 |
| --- | --- |
| `events/animation_event.cc`, `events/transition_event.cc`와 각 초기화 사전 | `script/src/events/payload.rs`는 이름, 경과 시간, 가상 요소, 애니메이션 객체를 보관합니다. 스크립트 생성자는 사전의 플래그를 따릅니다. 브라우저가 만든 이벤트는 고정 소스의 생성자처럼 버블링 및 취소를 허용합니다. |
| `animation/css/css_animations.cc`의 두 이벤트 위임 클래스 | `src/script/effects.rs`에서 Blitz가 정렬한 이벤트의 노드 ID를 실행기의 DOM 인덱스로 변환합니다. `script/src/main.rs`가 레이아웃 응답을 기다리는 동안에는 이벤트 처리기를 실행하지 않습니다. 같은 시각에 프레임 콜백이 있으면 이벤트를 먼저 전달합니다. |
| `animation/animatable.idl`, `animation/element_animations.cc`, `animation/css/css_animation.cc`, `animation/css/css_transition.cc` | `src/script/geometry.rs`에서 레이아웃 조회에 효과 목록을 포함합니다. `script/src/events/animations.rs`는 대상, 종류, 이름과 가상 요소를 기준으로 객체를 재사용하고 `playState`, `animationName`, `transitionProperty`를 제공합니다. |

0.75.0의 `tests/scripts/dom.rs`에 원본 9개 문서의 96건과 JS 도우미 한 개를 추가했습니다. 별도로 `tests/scripts/bitmap.rs`에서 `animation-delay-009.html`과 `010.html`을 각각 기준 문서와 대조합니다. 이전 12쌍 중 일치한 사례가 4쌍에서 6쌍으로 늘었습니다. 새로 시도한 이벤트 테스트 중 `animationevent-marker-pseudoelement.html`은 `::marker` 이벤트가 발생하지 않았고 `transition-events-with-document-change.html`은 iframe 문서 간 요소 이동을 지원하지 않아 실패했습니다. 다른 도우미가 필요한 14개 파일은 집계에 포함하지 않았습니다.

가상 시간은 CSS 이벤트를 관찰하거나 애니메이션 객체를 조회한 문서에서 다음 작업 시각과 16,666µs 간격의 프레임 중 이른 시점으로 진행합니다. 한 번에 최대 4,096단계를 처리합니다. 일반 문서의 타이머 묶음 처리 중 새로 등록한 처리기의 최초 이벤트, 같은 이름을 중복 사용한 효과의 개별 식별, 일시정지 중 상태 갱신과 프레임 경계에서의 이벤트 순서는 완전히 검증하지 않았습니다. `getAnimations()`는 하위 트리와 가상 요소를 열거하지 않습니다.

### Web Animations 재생 제어

| Chromium 156 Blink 원본 | 0.76.0의 Rust 구현 범위 |
| --- | --- |
| `dom/element.cc`, `animation/effect_input.cc`, `animation/timing_input.cc` | `script/src/events/animations/create.rs`가 키프레임 배열과 속성별 배열, 오프셋, 재생 시간, 지연, 반복과 방향을 읽습니다. CSS 선언을 검증한 뒤 `dom/bridge.rs`를 통해 렌더러용 스타일에 추가합니다. 문서의 속성과 스타일시트 목록을 변경하지 않습니다. 마지막 대상이 삭제되면 `src/script/tree.rs`에서 렌더러에 남은 내부 스타일시트를 정리합니다. |
| `animation/animation.cc`의 시각 변환, `SetCurrentTimeInternal`, `PlayInternal`, `pause`, `finish` | `script/src/events/animations/playback.rs`가 문서 시각과 효과 시각을 변환합니다. `src/script.rs`가 렌더러에 명령을 전달하고 다시 배치합니다. 일시정지 중에는 시작 시각이 없으며 무한 반복 효과를 강제로 종료하면 예외를 던집니다. |
| `animation/keyframe_effect.cc`, `animation/timing_calculations.cc` | 보간은 Stylo와 Blitz가 담당합니다. 가상 시각에서 재생, 정지, 탐색, 반복 방향 변경과 종료 후 재생을 검사합니다. `finished`의 정상 종료, CSS 취소 시 거부와 재생 후 새 Promise도 검사합니다. |

원본 WPT 후보 20개 문서 중 7개 문서의 14건이 모두 통과해 `tests/scripts/dom.rs`에 포함했습니다. 나머지 13개 문서에서 CSS 애니메이션과 전환의 취소, 효과 교체, 합성 순서, 일시정지, 재생 상태, 준비 시점, 전환의 현재 시각과 시작 시각에서 차이가 남았습니다. `tests/scripts/bitmap.rs`는 불투명도와 변환에 대한 `pause-and-set-time` 원본 2쌍을 500ms에서 픽셀 단위로 비교합니다. 대상과 기준 문서 모두 Rust 브라우저로 그립니다.

### Web Animations 효과와 진행률

| Chromium 156 Blink 원본 | 0.77.0의 Rust 구현 범위 |
| --- | --- |
| `animation/animation_effect.cc`, `animation/keyframe_effect.cc`, `animation/animation.cc` | `script/src/events/animations/keyframes.rs`가 생성자, 대상과 효과의 연결, 복사와 설정 조회를 구현합니다. `playback.rs`와 `script/src/main.rs`는 빈 효과와 활성 시간이 0인 효과에 렌더러 종료 이벤트가 없어도 대기 중인 완료 Promise를 처리합니다. |
| `animation/timing_input.cc`, `animation/timing.cc`, `animation/{optional_effect_timing,effect_timing,computed_effect_timing}.idl` | `timing.rs`가 밀리초 단위 옵션을 검증합니다. `getTiming()`과 `getComputedTiming()`은 매번 별도 객체를 만듭니다. 스크립트 효과에서 `updateTiming()`은 지정하지 않은 값을 보존합니다. `create.rs`는 변경된 시간 설정을 렌더러 선언에 반영합니다. |
| `animation/timing_calculations.cc` | `timing.rs`에서 1µs 허용 오차로 지연과 채우기 구간을 판정합니다. `iteration.rs`에서 소수 반복, 0과 무한대, 마지막 경계 및 역방향과 교대 방향의 진행률을 계산합니다. `easing.rs`에서 키워드, 세제곱 베지어와 계단 함수를 적용합니다. |

원본 `web-animations/timing-model/animation-effects` 문서 5개의 127건과 `interfaces/AnimationEffect/updateTiming.html`의 68건이 통과했습니다. `tests/scripts/dom.rs`가 원본 파일과 도우미를 읽어 검사합니다. 별도로 `getComputedTiming.html`의 41건 중 26건이 통과하고 15건은 `startTime` 값이 없어 실패합니다. 원본 `getComputedTiming-expected.txt`에 기록된 실패 이름과 오류 메시지가 모두 같은지 대조합니다. `src/engine.rs`는 CSS 애니메이션과 전환의 계산값 및 스타일, 일시정지 뒤 종료 시각, 재생 시간 변경에 따른 실제 픽셀 위치를 확인합니다.

실제 속성이 있는 스크립트 효과는 재생 속도 1, 반복 시작점 0, 종료 지연 0과 유한한 지속 시간으로 제한됩니다. 이 효과의 활성 시간을 0과 양수 사이에서 바꾸는 기능과 CSS에서 시작한 효과의 시간 설정 변경은 지원하지 않습니다. 키프레임 합성 및 편집, 효과 재할당, 임의 타임라인, 비동기 준비 절차와 자연 종료한 전환의 재생에도 한계가 있습니다. 이징과 렌더링의 수치 오차는 모든 곡선에 대해 검증하지 않았습니다.

### Web Animations 키프레임 읽기와 교체

| Chromium 156 Blink 원본 | 0.78.0의 Rust 구현 범위 |
| --- | --- |
| `animation/effect_input.cc`, `animation/base_keyframe.idl`, `animation/base_property_indexed_keyframe.idl` | `script/src/events/animations/frames.rs`에서 순회 가능한 입력과 속성별 배열을 구분하고 속성 접근 순서, 위치, 이징과 합성 옵션을 검사합니다. `src/script/cssom.rs`에서 속성값과 숫자형 CSS 계산식을 파싱합니다. |
| `animation/string_keyframe.cc`, `animation/keyframe_effect_model.cc` | `frames.rs`에서 빠진 위치를 분배하고 입력의 위치와 계산된 위치를 별도로 보존합니다. 조회할 때마다 새 객체를 반환합니다. CSS 애니메이션은 Stylo가 찾은 규칙의 명시적 선언을 다시 읽습니다. |
| `animation/keyframe_effect.cc` | `keyframes.rs`에서 복사, `getKeyframes()`, `setKeyframes()`와 대상 변경을 처리합니다. `create.rs`와 `animations.rs`는 대상을 옮길 때 렌더러의 규칙 이름을 새로 할당하고 이전 대상의 지연된 내부 이벤트를 걸러 냅니다. |

`web-animations/interfaces/KeyframeEffect`에서 확인한 문서 11개 중 7개 문서의 345건이 통과했습니다. `tests/scripts/dom.rs`에서 생성자 175건, 복사 5건, 합성 옵션 4건, 조회 1건, 키프레임 교체 80건과 입력 처리 80건을 검사합니다. `src/engine.rs`에서는 CSS 규칙 수정 후 재조회, 잘못된 위치 입력 시 기존 효과 보존, 대상 분리와 재연결 후 재생 상태, 이벤트와 화면 픽셀을 확인합니다.

0.79.0에서 `copy-constructor-revert-layer.html`의 2건도 통과했습니다. 남은 문서는 `iterationComposite.html`, `style-change-events.html`, `target.html`입니다. 누적 합성, 스타일 변경 시점, 가상 요소 및 다른 문서에 대한 동작이 불완전합니다. `composite`와 `iterationComposite`는 설정을 읽고 쓰는 범위까지만 구현했습니다. CSS에서 시작한 효과의 키프레임 교체와 대상 변경, 전환의 키프레임 조회, 생략된 CSS 양 끝점 생성은 지원하지 않습니다. 스크립트 입력의 시퀀스와 속성별 배열을 합친 키프레임 수는 각각 1,024개로 제한합니다.

### Web Animations 취소와 전체 진행률

| Chromium 156 Blink 원본 | 0.79.0의 Rust 구현 범위 |
| --- | --- |
| `animation/animation.cc`의 `cancel`, `finished`, `RejectAndResetPromise` | `script/src/events/animations/playback.rs`가 스크립트 효과에 적용한 스타일과 재생 시각을 초기화합니다. 대기 중인 완료 Promise를 거부하고, 다음 조회에서 새 Promise를 만듭니다. 이미 취소한 효과를 다시 취소해도 중복 이벤트를 보내지 않습니다. |
| `events/animation_playback_event.cc`, `events/animation_playback_event.idl`, `events/animation_playback_event_init.idl` | `payload.rs`가 `AnimationPlaybackEvent`의 숫자 및 null 시각을 변환합니다. `timers/frames.rs`에서 문서 시각을 읽고, 취소 이벤트를 대기열에 넣어 완료 Promise의 거부 처리 뒤에 전달합니다. |
| `animation/animation.cc`의 `overallProgress` | `animations/overall.rs`가 효과와 현재 시각의 유무, 길이가 0인 경우와 무한대인 경우를 구분하고 일반적인 진행률을 0에서 1 사이로 제한합니다. |

`tests/scripts/dom.rs`에서 `web-animations/interfaces/Animation`의 `cancel.html` 4건, `id.html` 2건, `oncancel.html` 1건과 `overallProgress.html` 6건, `KeyframeEffect/copy-constructor-revert-layer.html` 2건을 검사합니다. `src/engine.rs`에서 취소와 재시작, 중복 취소, 이벤트 순서와 생성자, 처리하지 않은 Promise 거부의 보고 여부, 취소 뒤 시각을 지정한 프레임의 픽셀을 확인합니다.

0.79.0에서는 CSS 애니메이션과 전환의 명시적 취소, 완료 이벤트, 비동기 재생 준비, 타임라인이 null인 상태에서의 시각 설정, CSS Typed OM 시각을 지원하지 않았습니다. 취소 이벤트는 DOM 작업 대기열을 사용하므로 다른 프레임 이벤트와의 정확한 순서는 미검증입니다. 0.79.0의 `timelineTime`은 마지막으로 갱신한 `document.timeline.currentTime`을 따랐습니다. 가상 시간에서 250ms 뒤 취소했을 때, `requestAnimationFrame`을 매 프레임 호출하면 둘 다 250ms이고 프레임 요청이 없으면 둘 다 0ms로 남는 사례를 확인했습니다.

0.79.0에서 추가로 실행한 `Animation` 원본 문서 9개는 당시 통과한 회귀 테스트 수에 포함하지 않았습니다. 0.79.0에서 `finished.html`은 22건 중 18건이 통과했습니다. 재생 시각을 끝까지 옮겼다가 같은 작업 안에서 되돌리면 완료 Promise가 너무 일찍 이행됩니다. 취소 시 준비 Promise가 거부되는 순서도 다릅니다. `effect.html` 2건, `pause.html` 3건, `pending.html` 4건, `play.html` 1건, `ready.html` 1건, `startTime.html` 3건이 실패했습니다. `constructor.html`과 `onfinish.html`에는 시간 초과가 있었습니다.

### 프레임 사이의 문서 시계

0.80.0에서 `animation/animation_clock.cc`와 `animation/animation_clock.h`의 프레임 시각 갱신과 작업별 시각 보존을 `script/src/timers/frames/animation_clock.rs`로 옮겼습니다. `script/src/main.rs`와 `script/src/timers/mod.rs`가 호스트 요청 및 예약 작업 시작을 알립니다. `frames.rs`에서 프레임 처리 시각을 기록합니다. 프레임 사이에 첫 조회가 들어오면 이전 시각에서 16,666µs 단위로 진행한 값을 사용하고, 같은 작업의 나머지 조회에도 그 값을 반환합니다. 내부 시각은 뒤로 가지 않으며 페이지가 읽는 값에는 기존 시간 정밀도 제한을 적용합니다.

`script/src/timers/frame_tests.rs`가 프레임 요청 없이 여러 타이머와 마이크로태스크에서 읽은 시각을 확인합니다. `src/engine.rs`의 취소 후 재생 검사는 250ms 시점의 문서와 이벤트 시각, 다른 요소에서의 재생과 일시정지, 완료 순서 및 최종 화면 위치를 확인합니다. 이 구현은 Chromium의 렌더링 수명 주기 전체나 실제 모니터의 가변 주사율을 모델링하지 않습니다. 호스트 요청을 작업 경계로 보는 방식, 숨겨진 문서와 여러 문서 사이의 동기화는 별도 검증이 필요합니다.

### 재생 준비와 완료 알림

| Chromium 156 Blink 원본 | 0.81.0의 Rust 구현 범위 |
| --- | --- |
| `animation/animation.cc`의 `NotifyReady`, `ResetPendingTasks`, `ready` | `script/src/events/animations/notifications.rs`에서 준비 작업과 Promise를 관리합니다. 대기 중에 재생과 일시정지를 번갈아 요청하면 같은 Promise를 유지합니다. 취소하면 준비와 완료 순서로 대기 중인 Promise를 거부합니다. 타임라인이 없는 애니메이션의 재생과 일시정지는 대기 상태를 유지합니다. |
| `ScheduleAsyncFinish`, `AsyncFinishMicrotask`, `CommitFinishNotification`, `finish` | `notifications.rs`와 `playback.rs`가 종료 시각에 도달하면 마이크로태스크에서 재생 상태를 다시 확인합니다. 명시적 `finish()`는 즉시 확정합니다. 일시적인 종료에서는 진행 중인 Promise를 보존합니다. |
| `QueueFinishedEvent`, `events/animation_playback_event.cc` | `animations.rs`, `bindings.rs`, `events/mod.rs`에서 이벤트 구독을 추적합니다. 렌더러에 없는 빈 효과도 완료 이벤트 리스너가 있으면 종료 시각에 처리합니다. 대상을 분리하거나 키프레임을 비웠을 때도 이 알림을 유지합니다. 대상 노드가 없으면 `script/src/main.rs`가 남은 종료 시각을 브라우저에 전달해 가상 시계를 진행합니다. `playback.rs`에서는 채우기 설정이 없어 화면에서 사라진 스크립트 효과를 다시 재생할 때 내부 규칙을 재생성합니다. |

`web-animations/interfaces/Animation`의 `finished.html` 22건, `onfinish.html` 7건, `pause.html` 5건, `pending.html` 4건, `ready.html` 4건이 통과했습니다. 원본 5개 문서 42건을 `tests/scripts/dom.rs`에서 검사합니다. `src/engine.rs`에는 일시적인 종료와 강제 종료의 순서, 취소 시 Promise 거부 순서, 이벤트 리스너만 등록한 효과의 반복 재생과 대상 분리, 완료 콜백에서 다시 재생한 요소의 화면 위치 검사가 있습니다.

준비 작업과 이벤트 전달은 DOM 작업 대기열을 사용합니다. Chromium의 컴포지터와 프레임 처리 순서를 온전히 구현하지 않았습니다. `startTime.html`에서 6건 중 5건이 통과했습니다. 가상 시각 0에 재생을 시작하면 준비 완료 뒤에도 시작 시각이 0이라 양수 조건을 충족하지 않습니다. 0.81.0에서는 `effect.html`의 효과 재할당, `play.html`의 실제 속성에 대한 음수 재생 속도, `constructor.html`의 다른 애니메이션에 연결된 효과와 iframe 대상에 관한 검사가 남아 있었습니다.

### 스크립트 애니메이션의 효과 교체와 분리

| Blink 원본 | Rust 구현 |
| --- | --- |
| `animation/animation.idl`, `animation/animation.cc`의 생성자와 `Animation::setEffect` | `script/src/events/animations/playback.rs`가 대입 값을 검사합니다. 생성자와 대입 모두 `keyframes.rs`의 `assign`을 거칩니다. 같은 객체를 다시 지정하면 아무 작업도 하지 않습니다. 새 효과가 다른 애니메이션에 연결돼 있으면 해당 연결을 먼저 풉니다. |
| `animation/keyframe_effect.cc`의 `Attach`, `Detach` | `keyframes.rs`의 `update`가 대상 요소의 목록과 효과의 연결을 갱신하고 재생 시각을 새 렌더링 규칙에 적용합니다. 교체할 수 없는 입력은 기존 연결을 바꾸기 전에 거부합니다. |
| `animation/timing_calculations.cc`의 단계와 반복 진행률 | `dom/bridge.rs`에서 문서 스냅숏마다 시각을 한 번 읽습니다. 활성 시간이 0이면 `timing.rs`로 채우기 단계와 진행률을 구합니다. `create.rs`가 일시정지한 내부 CSS 규칙으로 해당 위치를 보간하며, `animations.rs`는 이 규칙을 이벤트 및 애니메이션 목록에서 제외합니다. |

원본 `web-animations/interfaces/Animation/effect.html`의 2건을 `tests/scripts/dom.rs`에서 검사합니다. `src/engine.rs`의 회귀 검사 6건은 생성자와 대입을 통한 효과 이전, 일시정지 시각과 화면 위치, 잘못된 입력을 거부한 뒤의 상태, 재생 중 교체한 효과의 완료 시점과 Promise, 지연이 있는 0ms 효과의 방향과 소수 반복 횟수를 다룹니다. 세 검사에서 실제 픽셀 경계도 확인합니다.

0.82.0에서 별도로 실행한 원본 두 문서는 일부 검사에서 차이가 있어 당시 전체 통과 목록에 포함하지 않았습니다.

- `web-animations/interfaces/Animation/constructor.html`은 9건 중 8건이 통과했습니다. 다른 애니메이션의 효과를 가져오는 검사는 통과했고 iframe 안의 요소를 대상으로 하는 검사는 시간 초과입니다.
- `web-animations/timing-model/animations/setting-the-target-effect-of-an-animation.html`은 7건 중 6건이 통과했습니다. 남은 1건은 0.83.0에서 대기 중인 재생 속도를 적용하면서 통과했습니다.

CSS 애니메이션과 전환의 효과 교체, 문서 간 동기화, 합성 순서와 컴포지터 이벤트는 미완성입니다. 0.82.0에서 `play.html`의 음수 재생 속도와 `startTime.html`의 준비 시각 문제도 발견했습니다.

효과를 옮길 때마다 `getAnimations()`와 `getComputedStyle()`을 읽는 추가 실험에서 두 애니메이션은 각각 250ms와 750ms에 일시정지했습니다. 한 번에 10회, 또는 20ms 간격으로 8회씩 총 64회 옮기면 매번 화면 위치와 목록이 일치하고 내부 CSS 이벤트가 노출되지 않았습니다. 한 번에 32회 옮기면 `src/script.rs`의 한 번의 스크립트 처리당 레이아웃 조회 한도 128회를 넘습니다. 조회를 줄이는 작업이 남아 있습니다.

### 재생 속도, 역재생과 문서 타임라인 연결

| Blink의 `animation/animation.idl`, `animation/animation.cc` | Rust 구현 |
| --- | --- |
| `setPlaybackRate`, `updatePlaybackRate`, `ApplyPendingPlaybackRate`, `NotifyReady` | `script/src/events/animations/playback.rs`에서 기존 시각을 구하고 즉시 적용할 속도와 대기 중인 속도를 구분합니다. `notifications.rs`가 준비를 완료할 때 대기 중인 속도를 적용합니다. 대입은 대기 중인 변경을 지우고, 연속된 갱신 요청은 마지막 값을 사용합니다. |
| `PlayInternal`, `ReverseInternal` | `playback.rs`의 `play_position`과 `reverse`가 재생 방향과 현재 시각에 따라 처음 또는 끝에서 다시 시작합니다. 끝이 무한한데 끝으로 이동해야 하거나 타임라인이 없을 때는 기존 요청을 유지하고 `InvalidStateError`를 반환합니다. |
| `setTimeline`, `setStartTime`, `setCurrentTime` | 문서 시계에서 분리한 동안 시작 시각과 일시정지한 위치를 구분합니다. `notifications.rs`에서 대기 중인 준비 작업의 예약을 취소하고 재연결할 때 같은 Promise로 예약을 재개합니다. |
| `CalculateCurrentTime`, `UpdateFinishedState` | `animations.rs`와 `playback.rs`가 속도에 맞춰 다음 종료 시각을 구합니다. `create.rs`는 스크립트 시계에서 구한 진행률을 일시정지한 CSS 규칙에 반영합니다. `script/src/main.rs`와 `src/script/effects.rs`가 가상 시간의 요청 시점에 맞춰 프레임을 갱신합니다. 실제 시간에서는 초당 60회까지 화면 갱신을 예약합니다. |

`tests/scripts/dom.rs`에서 원본 문서 8개의 검사 74건을 실행합니다. `web-animations/interfaces/Animation/play.html` 1건과 `web-animations/timing-model/animations` 아래의 재생 13건, 역재생 18건, 지연 중 역재생 완료 1건, 속도 대입 8건, 속도 갱신 10건, 효과 교체 7건, 타임라인 교체 16건입니다. `tests/scripts/events.rs`가 원본의 인용 부호와 절대 경로를 처리해 같은 `testcommon.js`를 삽입합니다.

`tests/scripts/bitmap.rs`의 `reverse-running-animation.html` 검사는 20ms에 상자가 빨갛게 그려졌는지 검사한 뒤 200ms에 초록색이 된 640×500 화면을 `reverse-running-animation-ref.html`과 비교합니다. 두 문서 모두 Rust 브라우저로 그립니다. `src/engine.rs`의 다섯 검사는 배속과 방향 변경, 0배속, 효과 이전, 문서 시계 분리와 복원, 잘못된 입력과 실패한 역재생, 타이머가 없는 상태의 픽셀 위치를 다룹니다.

스크립트로 만든 애니메이션과 해당 문서의 타임라인에 한정됩니다. CSS 애니메이션과 전환의 배속 변경, 스크롤 타임라인, 다른 문서의 시계, 컴포지터와의 프레임 동기화는 지원하지 않습니다. 보간에 사용하는 CSS 규칙의 합성 순서와 세부 이징, 실제 모니터 주사율에 따른 시각 일치도 추가 검증이 필요합니다. `startTime.html`의 가상 시각 0과 `constructor.html`의 iframe 문제는 남아 있습니다.

0.83.0에서 별도로 조사한 `pausing-an-animation.html`은 6건 중 4건이 통과했습니다. 일시정지 요청이 대기 중일 때와 그 요청을 중단할 때 기존 시작 시각을 유지해야 하는 2건은 0.84.0에서 통과했습니다. `setting-the-current-time-of-an-animation.html`은 당시 10건 중 9건이 통과했고 CSS Typed OM 입력에서 차이가 있었습니다. `navigator.userAgent`가 없어 `resources/timing-override.js`가 중단되는 문서는 통과 건수에 포함하지 않았습니다.

### CSS 숫자와 애니메이션 시각

| Blink 원본 | Rust 구현 |
| --- | --- |
| `css/cssom/css_numeric_value.cc`, `css_unit_value.cc`, `css_style_value.idl`, `css_unit_values.idl` | `script/src/events/numeric.rs`와 `script/src/css.rs`가 `CSSStyleValue`, `CSSNumericValue`, `CSSUnitValue` 상속 관계, 단일 숫자 토큰 파싱, 단위별 생성 함수, `type()`, `equals()`, `to()`를 처리합니다. 숫자 부분을 원본에서 다시 읽어 64비트 정밀도를 유지합니다. |
| `css/css_primitive_value.cc`의 `ConversionToCanonicalUnitsScaleFactor` | `numeric.rs`의 `canonical`이 같은 차원의 절대 단위끼리 변환합니다. 문맥이 필요한 상대 길이를 절대 길이로 바꾸는 기능은 지원하지 않습니다. |
| `animation/animation.cc`의 `ConvertCSSNumberishToTime`, `setStartTime`, `CommitPendingPause`, `QueueFinishedEvent` | `script/src/events/animations/playback.rs`가 문서 타임라인의 설정값을 밀리초로 바꿉니다. `notifications.rs`는 대기 중인 일시정지의 시작 시각을 유지하고 준비 완료 시 지웁니다. 이벤트 시각은 완료 시에 저장하며, 완료 Promise의 콜백에서 등록한 리스너도 이어지는 이벤트를 받습니다. |
| `execution_context/navigator_base.cc`의 `userAgent` | `src/network.rs`가 패키지 버전으로 만든 HTTP 식별 문자열을 `src/script.rs`가 문서 실행기에 전달합니다. `script/src/main.rs`에서 읽기 전용 `navigator.userAgent`로 공개합니다. `tests/scripts/network_fetch.rs`는 문서 요청과 `fetch()`의 실제 헤더를 JavaScript 값과 대조합니다. 이 구현의 제품명은 `ChromiumRust`입니다. |

`compare-css-units.sh`는 고정 원본에서 단위 열거형과 변환 계수 함수, 해상도 상수와 원주율을 추출합니다. `css-units-reference.cc`는 길이, 각도, 시간, 주파수, 해상도의 단위 쌍 89개에 대해 변환 비율을 구합니다. 헤드리스 Rust 브라우저에서 각 쌍마다 입력 7개를 변환하고 단위명과 숫자를 비교합니다. 623건의 허용 오차는 기준값의 절댓값과 1 중 큰 쪽의 10⁻¹²배입니다. C++은 비교용 프로그램에서만 사용합니다.

`tests/scripts/dom.rs`에 원본 WPT 15개 문서의 검사 200건을 추가했습니다.

- `animation-seek` 106건에는 취소 8건, 강제 완료 21건, 일시정지 6건, 재생 상태 16건, 현재 시각 설정 10건, 시작 시각 설정 13건, 현재 시각 조회 5건, 완료 상태 갱신 27건이 포함됩니다.
- `css-typed-units` 94건은 단위값 생성자와 값 변경 37건, 단위별 생성 함수 34건, 절대 길이·글꼴 상대 길이·시간·주파수 생성 함수 23건입니다.

0.84.0에서 별도로 조사한 `parse.tentative.html`과 `equals.tentative.html`은 복합 수식 객체가 없어 일부 검사가 실패했고 0.85.0에서 모두 통과했습니다. `startTime.html`은 가상 시각 0에서 시작 시각이 양수여야 한다는 검사가 실패합니다. `start-time-compat.html`의 프레임별 시작 시각과 `constructor.html`의 iframe 대상 검사는 시간 초과입니다. 이 문서들은 전체 통과 건수에서 제외했습니다.

### 라이선스

각 소스의 저작권 표시와 라이선스는 NOTICES, CHROMIUM-LICENSE, V8-LICENSE, SKIA-LICENSE, BOA-STRING-LICENSE, WPT-LICENSE.md, LGPL-2.1에 있습니다. 포함된 Blitz 그리기 모듈의 원본 라이선스는 paint/LICENSE-MIT에 있습니다.

## CSS Typed OM 수식과 애니메이션 시간 변환 (0.85.0)

| Blink 원본 | Rust 대응 코드와 동작 |
| --- | --- |
| `css/cssom/css_numeric_value_type.cc` | `script/src/events/numeric/dimension.rs`가 길이, 각도, 시간, 주파수, 해상도, 비율 단위(fr), 백분율의 지수와 백분율 기준 차원을 계산합니다. |
| `css_math_{sum,product,negate,invert,min,max,clamp}.cc`, `css_numeric_array.idl` | `numeric/math.rs`가 7개 수식 객체와 피연산자 목록, 산술 메서드, 문자열 변환 및 구조 비교를 구현합니다. 하위 단위 객체를 바꾸면 계산 결과도 바뀝니다. |
| `css_numeric_value.cc`의 `parse`, `CalcToNumericValue` | `numeric/parser.rs`가 CSS 토큰에서 괄호, 연산자 우선순위, 덧셈·뺄셈 공백을 검사하고 변환 가능한 리터럴을 계산합니다. `calc()`, `-webkit-calc()`, `min()`, `max()`, `clamp()`를 처리합니다. |
| `css_numeric_sum_value.h`, 각 연산의 `SumValue`, `CSSNumericValue::to`, `toSum` | `numeric/conversion.rs`가 표준 단위별 항을 모으고 곱과 역수의 단위를 약분합니다. `toSum()`은 인자가 없으면 단위명 순으로, 있으면 지정된 순서대로 호환 단위를 한 번씩 소진합니다. |
| `animation/animation.cc`의 `ConvertCSSNumberishToTime` | `numeric.rs`가 수식을 단일 숫자나 밀리초로 환산해 문서 타임라인에 전달합니다. 잘못된 시간을 대입하면 기존 위치가 유지됩니다. |

`compare-css-dimensions.sh`는 고정된 Blink 클래스와 구현에서 자료 저장용 벡터 및 검사 매크로만 어댑터로 대체합니다. `css-dimensions-reference.cc`가 단위 없는 수와 7개 기본 차원, 역수, 제곱, 시간과의 곱, 백분율이 섞인 합으로 입력 35개를 구성합니다. 모든 순서쌍에 덧셈과 곱셈을 적용해 나온 지수와 백분율 기준, 연산 거부 여부를 헤드리스 Rust 브라우저에서 2,450건 대조합니다. C++ 코드는 검증 때만 사용합니다.

`tests/scripts/dom.rs::css_typed_math_wpt`는 고정 WPT의 HTML 4개와 JS 7개에서 총 201건을 실행합니다. JS 문서의 `META`가 지정한 `testhelper.js`는 별도 스크립트로 먼저 실행합니다. `.any.js`는 Window 환경에서만 검증했습니다. `src/engine.rs`는 수식의 재파싱과 잘못된 입력, 피연산자 변경에 따른 600ms에서 750ms로의 이동, 최종 150px 경계의 픽셀도 확인합니다.

현재 구현은 수식 파싱에 피연산자와 함수 등 4,096개, 중첩 단계 32개, 객체 트리에 깊이 64와 펼친 노드 65,536개, 곱을 전개할 때 생성하는 항에 누적 16,384개 한도를 둡니다. 이 한도는 자체 자원 보호용입니다. Blink의 모든 단순화 규칙, 무한대·NaN·0으로 나누기의 특수값, `CSSMathRandom`, 문서 스타일을 참조하는 단위 변환과 전체 Typed OM 스타일 맵은 검증 범위에 포함되지 않습니다.

0.85.0의 별도 조사에서 원본 WPT `css/css-typed-om/stylevalue-serialization/cssMathValue.tentative.html`은 25건 모두 통과했습니다. 같은 경로의 `cssUnitValue.tentative.html`은 6건 중 4건만 통과했습니다. `CSSStyleValue.parse("width", "1px")`와 `attributeStyleMap.get("width")`에서 얻은 값을 변경하는 2건이 실패했습니다. `css/css-typed-om/parse-calc-expressions.html`도 속성 이름을 받는 `CSSStyleValue.parse()`가 없어 2건 모두 실패했습니다. 이 세 문서는 위 201건에 포함하지 않았습니다.

## CSS Typed OM 속성 파싱과 스타일 맵 (0.86.0)

| Blink 원본 (`core/css/cssom`) | Rust 구현 |
| --- | --- |
| `css_style_value.cc`, `style_value_factory.cc`, `css_keyword_value.cc`, `css_unsupported_style_value.cc` | `script/src/events/numeric.rs`와 `script/src/events/dom/cssom/typed.rs`가 `CSSStyleValue.parse()`, `parseAll()`, `CSSKeywordValue`를 제공합니다. `src/script/cssom.rs`의 Stylo 선언 파서로 속성과 값을 검사합니다. 지원하는 목록형 속성은 최상위 쉼표를 기준으로 나누고, 단축 속성은 원래 속성에 묶인 기본 객체로 반환합니다. |
| `css_unparsed_value.cc`, `css_style_variable_reference_value.cc` | `typed/segments.rs`가 문자열과 변수 참조의 순서, 인덱스 변경, 중첩 대체 값, 식별자 이스케이프 및 순환 참조를 처리합니다. |
| `style_property_map_read_only_main_thread.cc`, `style_property_map.cc`, `inline_style_property_map.cc`, `declared_style_property_map.cc` | `typed/maps.rs`, `dom/mod.rs`, `dom/sheets/rules.rs`가 요소와 규칙의 기존 선언에 연결합니다. 여러 값을 변경할 때는 전체 검사가 성공한 뒤 선언을 반영합니다. 변수 참조가 남아 있는 단축 속성의 하위 목록에는 값을 덧붙일 수 없습니다. |
| `computed_style_property_map.cc` | `src/script/cssom.rs`에서 계산된 개별 속성값을 일괄 직렬화합니다. `dom/cssom.rs`는 최근 요소의 결과를 DOM 변경과 호스트 실행 시점에 무효화합니다. `getComputedStyle()`의 레이아웃 의존 값과 구분해 너비 백분율과 `min-width: auto`를 유지합니다. |

`compare-css-typed-order.sh`는 고정한 Blink의 `ComparePropertyNames` 함수 본문을 추출합니다. `css-typed-order-reference.cc`가 문자열을 UTF-16 코드 단위로 비교합니다. Rust가 노출한 속성에 사용자 정의 속성 9개를 추가한 뒤 302개 이름의 집합과 정렬 순서를 비교했습니다. 개별 속성의 전체 지원 여부는 이 검사로 판단할 수 없습니다.

`tests/scripts/dom.rs`의 원본 WPT 60개 문서에서 309건을 확인했습니다. 속성 파싱과 객체 생성 60건, 문자열 변환 41건, 인라인 스타일 78건, 스타일시트 규칙 85건, 계산된 스타일 45건입니다. 0.85.0에서 실패한 4건이 이 안에 포함됩니다. `.any.js`는 Window 환경에서 실행합니다. 별도 충돌 재현 문서 2개는 표현할 수 없는 테두리 단축 속성과 문서에서 분리된 요소를 대상으로 실행 종료 상태와 오류 출력, 본문을 확인합니다. `src/engine.rs`에서 잘못된 목록 수정의 원자성, 사용자 정의 속성의 대소문자, 대체 값 순환과 요소 너비 80px 경계도 검사합니다.

`the-stylepropertymap/inline/attribute-changed-callback.html`은 0.86.0에서 사용자 정의 요소 등록 단계까지 실행됐고 0.87.0에서 통과했습니다. 모든 속성의 목록 문법과 전용 객체, 중첩 함수 안의 변수 참조 분해, 단축 속성의 계산값 직렬화, 애니메이션 중 모든 캐시 무효화 경로 및 작업자 환경은 아직 원본과의 일치를 검증하지 못했습니다. 깊은 대체 값이나 과도하게 긴 문자열을 제한하는 자체 한도도 있습니다.

## 사용자 정의 요소와 이동 콜백 (0.87.0)

| Chromium 원본 | Rust 구현 |
| --- | --- |
| `core/html/custom/custom_element.{h,cc}`, `core/dom/document.cc` | `src/blink/shadow_names.rs`에서 이름의 첫 글자, 하이픈, ASCII 대문자와 금지 문자, 예약 이름 8개를 검사합니다. Shadow DOM과 요소 등록이 검사 함수를 공유합니다. |
| `custom_element_registry.{idl,cc}`, `custom_element_upgrade_sorter.cc`, `bindings/core/v8/script_custom_element_definition_builder.cc` | `script/src/events/dom/custom.rs`가 등록 중 재진입을 검사하고 프로토타입에서 콜백을 읽습니다. 등록된 이름과 생성자, 대기 중인 Promise를 보관합니다. 전역 레지스트리에 등록하면 닫힌 섀도 트리를 포함한 문서 순서로 기존 요소를 찾습니다. |
| `v8_html_constructor.cc`, `script_custom_element_definition.cc`, `custom_element_definition.cc`, `custom_element_construction_stack.cc` | `custom/construction.rs`에서 새 요소의 생성과 기존 요소의 업그레이드를 처리합니다. 기존 요소는 생성자에서 한 번만 가져올 수 있습니다. 생성 결과의 노드 유형과 소속 문서, 이름과 속성 등을 검사합니다. |
| `custom_element_reaction*.cc`, `ce_reactions_scope.cc`, `core/dom/node.cc` | `custom/reactions.rs`, `edit.rs`, `parser.rs`, `attributes.rs`, `bridge.rs`, `shadow.rs`가 속성 변경과 트리 편집에 따른 콜백을 호출합니다. 삽입 전에 업그레이드와 연결 콜백을 구분해 부모 콜백이 자식을 다시 삽입해도 같은 업그레이드를 반복하지 않습니다. 이동 콜백이 없으면 분리와 연결 콜백을 순서대로 호출합니다. |

`compare-custom-element-names.sh`는 고정한 Blink의 `IsValidName`, `ParseElementLocalName` 본문과 예약 이름 목록을 추출합니다. 검사용 C++ 프로그램에는 빈 임베더 이름 목록을 사용합니다. ASCII 128자를 세 위치에 넣은 이름 384개, 예약 이름 8개, 한글과 비 BMP 문자 등을 포함한 추가 사례 22개에서 Rust의 등록 성공 및 오류 유형을 대조합니다. 브라우저와 스크립트 실행 파일에는 이 프로그램을 링크하지 않습니다.

`tests/scripts/dom.rs`에 원본 WPT 11개 문서의 59건을 추가했습니다. 사용자 정의 요소 49건과 CSS Typed OM의 인라인 스타일 변경 10건입니다. 별도로 `when-defined-reentry-crash.html`에서 실행 종료 상태, 오류 출력과 본문을 확인합니다. `src/engine.rs`는 80px 경계 양쪽 픽셀, 이동 시 포커스와 콜백, 등록 실패 후 재시도와 닫힌 섀도 트리의 순서, HTML 조각 재삽입, 잘못된 생성 결과를 검사합니다.

추가로 실행한 `CustomElementRegistry.html`, `Document-createElement.html`, `adopted-callback.html`, `connected-callbacks*.html` 중 일반 문서와 HTML 조각 문서, `disconnected-callbacks.html`, `custom-element-reaction-queue.html`, `enqueue-custom-element-callback-reactions-inside-another-callback.html`은 일부 실패 또는 시간 초과로 통과 수에서 제외했습니다. 다른 창의 레지스트리와 iframe, 비활성 문서 사이의 소유권 변경, 중첩 반응 큐 전체 순서는 미완성입니다. 강한 참조 유지 검사는 GC 보조 스크립트가 없어 실행하지 않았습니다. 폼 연동, 범위별 레지스트리 초기화, 모든 내장 요소 확장도 남아 있습니다. `:defined`는 스크립트 선택자에서 처리하며 스타일시트 적용과 다시 그리기는 아직 검증하지 못했습니다.
