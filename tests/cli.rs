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
        vec!["--headless"],
        vec!["--profile", "../escape"],
        vec!["--profile", "/tmp"],
        vec!["--temporary", "--profile", "save"],
        vec!["--headless", "--profile", "save", "https://example.org"],
        vec!["--home", "https://example.org"],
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
        command
            .env_remove("TEST_EXIT")
            .env("XDG_DATA_HOME", dir)
            .env("TMPDIR", dir)
            .arg("--browser")
            .arg(executable);
        command
    }

    #[test]
    fn opens_a_gui_without_urls_and_preserves_user_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let profile = dir.join("chromium-rust/profiles/default");
        let first = fake_browser(dir).output().unwrap();
        assert!(first.status.success());
        let port = fs::read_to_string(profile.join("start.port")).unwrap();
        let home = format!("http://127.0.0.1:{}/", port.trim());
        assert!(String::from_utf8(first.stdout).unwrap().contains(&home));
        let prefs = profile.join("Default/Preferences");
        assert!(fs::read_to_string(&prefs).unwrap().contains(&home));
        fs::write(&prefs, "{}").unwrap();
        fs::create_dir(profile.join("Default/Sessions")).unwrap();
        let restore = fake_browser(dir).output().unwrap();
        assert!(restore.status.success());
        assert!(
            String::from_utf8(restore.stdout)
                .unwrap()
                .contains("--restore-last-session")
        );
        let forced = fake_browser(dir).arg("--home").output().unwrap();
        assert!(String::from_utf8(forced.stdout).unwrap().contains(&home));
        assert_eq!(fs::read_to_string(prefs).unwrap(), "{}");
    }

    #[test]
    fn named_and_temporary_profiles_are_separate() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let saved = fake_browser(dir)
            .args(["--profile", "개발", "--new-window"])
            .output()
            .unwrap();
        assert!(saved.status.success());
        assert!(
            String::from_utf8(saved.stdout)
                .unwrap()
                .contains("--new-window")
        );
        let isolated = fake_browser(dir).arg("--temporary").output().unwrap();
        assert!(isolated.status.success());
        assert_cleaned(&String::from_utf8(isolated.stdout).unwrap(), dir);
        assert!(
            dir.join("chromium-rust/profiles/개발/Default/Preferences")
                .is_file()
        );
        assert!(!dir.join("chromium-rust/profiles/default").exists());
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
