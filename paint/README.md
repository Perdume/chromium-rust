# Rust 그리기 모듈

이 디렉터리는 [Blitz의 blitz-paint 0.3.0-beta.8](https://github.com/DioxusLabs/blitz/tree/f3e1f422d83778d62e88aeb1641abe571bd9a7dd/packages/blitz-paint)을 바탕으로 합니다. crates.io 패키지의 SHA-256은 `e8f55c1c1f8e4cfcfa58e70d41a1ea25ac2e99134d49da1bb6c03147fed88298`입니다. 원본 Rust 파일과 Cargo 메타데이터를 커밋 `6b18fe4`에 저장했습니다. 원본 부분에는 [MIT 라이선스](LICENSE-MIT)를 적용합니다.

0.6.0에서 Chromium Rust가 변경한 부분은 다음과 같습니다.

- 상위 Cargo 작업공간에서 함께 빌드합니다. JavaScript 실행기는 기존의 별도 작업공간을 유지합니다.
- `src/blink`에 원본 Blink의 고정소수점 연산, 모서리와 종횡비 계산을 옮겼습니다. 이 부분의 저작권과 라이선스는 [원본 고지](../upstream/NOTICES)에 따릅니다.
- `src/kurbo_css/css_box.rs`에서 모서리 반경을 제한합니다. `src/render.rs`는 이미지의 배경과 테두리를 먼저 그리고, 안쪽 영역을 계산해 SVG와 래스터 이미지에 적용합니다.
- 기존 `src/sizing.rs`의 부동소수점 배치 계산을 교체했습니다. `paint_scene`에 전달하는 콜백으로 문서에서 선택한 이미지의 밀도를 읽습니다. CSS 길이 해석에는 Stylo를, 경로 생성과 래스터화에는 Kurbo와 Vello CPU를 사용합니다.

[대응표 및 검증 절차](../upstream/README.md)를 참고하세요.
