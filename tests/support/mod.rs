use std::{path::PathBuf, process::Command};

pub fn worker() -> PathBuf {
    if let Some(exe) = std::env::var_os("CHROMIUM_RUST_TEST_BIN") {
        return std::fs::canonicalize(exe)
            .unwrap()
            .with_file_name("chromium-rust-js");
    }
    // The two packages have independent ICU4X dependency graphs.
    // Use the distributed worker profile for IPC tests. The unoptimized
    // interpreter can exhaust the two-second CPU limit on a single WPT
    // document. Keep the same process limits in every build.
    let result = Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--release",
            "--manifest-path",
            "script/Cargo.toml",
            "--target-dir",
            "script/target",
        ])
        .status()
        .unwrap();
    assert!(result.success());
    std::fs::canonicalize("script/target/release/chromium-rust-js").unwrap()
}
