use std::process::Command;

fn launcher() -> Command {
    Command::new(env!("CARGO_BIN_EXE_chromium-rust"))
}

#[test]
fn help_does_not_require_chromium() {
    let output = launcher().arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("--browser") && help.contains("--headless"));
}

#[test]
fn rejects_invalid_inputs_before_starting_the_browser() {
    for args in [
        vec![],
        vec!["example.org"],
        vec!["https://"],
        vec!["file:///etc/passwd"],
        vec!["javascript:alert(1)"],
        vec!["--", "--no-sandbox"],
        vec!["https://example.org", "data:text/plain,text"],
        vec!["--headless", "http://localhost", "https://example.org"],
    ] {
        let output = launcher()
            .args(["--browser", "missing-chromium-for-test"])
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn explains_a_missing_browser() {
    let output = launcher()
        .args([
            "--browser",
            "missing-chromium-for-test",
            "https://example.org",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--browser"));
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn fake_browser(dir: &Path) -> Command {
        let executable = dir.join("test browser");
        fs::write(
            &executable,
            r#"#!/bin/sh
for arg do
    case "$arg" in
        --user-data-dir=*) test -d "${arg#*=}" || exit 99 ;;
    esac
    printf '%s\n' "$arg"
done
exit "${TEST_EXIT:-0}"
"#,
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let mut command = launcher();
        command.env("TMPDIR", dir).arg("--browser").arg(executable);
        command
    }

    fn assert_cleaned(args: &str, dir: &Path) {
        let profile = args
            .lines()
            .find_map(|arg| arg.strip_prefix("--user-data-dir="))
            .unwrap();
        assert_eq!(Path::new(profile).parent(), Some(dir));
        assert!(!Path::new(profile).exists());
    }

    #[test]
    fn passes_each_tab_as_one_argument_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let output = fake_browser(dir.path())
            .args([
                "https://example.org/한글 test?q=1&b=2",
                "http://localhost:3000",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let args = String::from_utf8(output.stdout).unwrap();
        assert!(!args.contains("--headless"));
        assert!(args.ends_with(
            "https://example.org/%ED%95%9C%EA%B8%80%20test?q=1&b=2\nhttp://localhost:3000/\n"
        ));
        assert_cleaned(&args, dir.path());
    }

    #[test]
    fn forwards_headless_failure_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let output = fake_browser(dir.path())
            .env("TEST_EXIT", "23")
            .args(["--headless", "http://localhost"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(23));
        let args = String::from_utf8(output.stdout).unwrap();
        assert!(args.lines().any(|arg| arg == "--headless"));
        assert_cleaned(&args, dir.path());
    }
}
