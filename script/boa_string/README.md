# Boa string integration

Based on [boa_string 0.22.0](https://github.com/boa-dev/boa/tree/337a3668a0dc86dd401ea20906e782249a64a228/core/string)
from crates.io. See LICENSE-MIT. The sources in src/str.rs and src/lib.rs
use the local chromium-number crate for JsStr::to_number and conversion
from f64 to JsString. The formatted string is always ASCII. The f32 path
and integer conversions retain their original formatters.

The code point fallback uses Option::map_or for Clippy on Rust 1.101.
