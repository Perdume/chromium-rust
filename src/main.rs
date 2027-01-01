mod home;
mod landscape;
mod profile;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use clap::{CommandFactory, Parser, error::ErrorKind};
use url::Url;

/// Chromium 데스크톱을 시작합니다. 주소를 생략하면 기본 프로필의 세션을 엽니다.
#[derive(Parser)]
#[command(version)]
struct Options {
    /// Chromium 실행 파일 이름 또는 경로
    #[arg(long, default_value = "chromium", value_name = "PATH")]
    browser: PathBuf,

    /// 주소 하나를 창 없이 엽니다. 종료하려면 Ctrl+C를 누르세요.
    #[arg(long)]
    headless: bool,

    /// 이름별로 프로필과 세션을 저장합니다
    #[arg(long, value_name="NAME", value_parser=profile::parse_name, conflicts_with_all=["temporary","headless"])]
    profile: Option<String>,

    /// 종료할 때 프로필을 삭제합니다
    #[arg(long)]
    temporary: bool,

    /// 시작 화면을 명시적으로 요청합니다
    #[arg(long, conflicts_with_all=["urls","headless"])]
    home: bool,

    /// 새 창으로 엽니다
    #[arg(long, conflicts_with = "headless")]
    new_window: bool,

    /// 탭으로 열 HTTP 또는 HTTPS 주소. 주소만 지정하면 임시 프로필을 사용합니다.
    #[arg(value_name = "URL", value_parser = web_url)]
    urls: Vec<Url>,
}

fn web_url(input: &str) -> Result<Url, &'static str> {
    let url =
        Url::parse(input).map_err(|_| "올바른 웹 주소를 입력하세요. 예: https://example.org")?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("HTTP와 HTTPS 주소만 열 수 있습니다.");
    }
    Ok(url)
}

// Terminal interrupts also reach Chromium. Allow it to shut down before
// falling back to killing it, and keep the profile alive until it exits.
fn wait_for_browser(mut child: Child, interrupt: Receiver<()>) -> std::io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if interrupt.recv_timeout(Duration::from_millis(100)).is_ok() {
            for _ in 0..10 {
                if let Some(status) = child.try_wait()? {
                    return Ok(status);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            child.kill()?;
            return child.wait();
        }
    }
}

fn browser_command(options: &Options, profile: &Path, home: Option<&home::Home>) -> Command {
    let mut profile_arg = OsString::from("--user-data-dir=");
    profile_arg.push(profile);

    let mut command = Command::new(&options.browser);
    command.args(["--no-first-run", "--no-default-browser-check"]);
    command.arg(profile_arg);
    if options.headless {
        command.arg("--headless");
    } else if let Some(home) = home {
        command
            .env("LANGUAGE", "ko")
            .args(["--lang=ko", "--class=Chromium-rust"]);
        let previous_session = profile.join("Default/Sessions").is_dir();
        if !previous_session {
            command.arg("--start-maximized");
        }
        if options.new_window {
            command.arg("--new-window");
        }
        if options.urls.is_empty() {
            if home.is_primary() && !options.home && previous_session {
                command.arg("--restore-last-session");
            } else {
                command.arg(&home.url);
            }
        }
    }
    command.args(options.urls.iter().map(Url::as_str));
    command
}

fn run(options: Options) -> Result<ExitCode, String> {
    let (sender, interrupt) = mpsc::sync_channel(1);
    ctrlc::set_handler(move || {
        let _ = sender.try_send(());
    })
    .map_err(|e| format!("종료 신호를 처리할 수 없습니다. {e}"))?;

    let name = if options.temporary || options.headless {
        None
    } else {
        options
            .profile
            .as_deref()
            .or_else(|| options.urls.is_empty().then_some("default"))
    };
    let profile =
        profile::Profile::open(name).map_err(|e| format!("프로필을 열 수 없습니다. {e}"))?;
    let home = if options.headless {
        None
    } else {
        let page = home::Home::start(profile.path())
            .map_err(|e| format!("시작 화면을 열 수 없습니다. {e}"))?;
        profile
            .initialize(&page.url)
            .map_err(|e| format!("홈 버튼 설정 실패. {e}"))?;
        Some(page)
    };
    let child = browser_command(&options, profile.path(), home.as_ref())
        .spawn()
        .map_err(|e| {
            format!(
                "{} 실행 실패. --browser 경로를 확인하세요. {e}",
                options.browser.display()
            )
        })?;

    let status =
        wait_for_browser(child, interrupt).map_err(|e| format!("Chromium 종료 대기 실패. {e}"))?;
    drop(home);
    profile
        .close()
        .map_err(|e| format!("임시 프로필을 삭제할 수 없습니다. {e}"))?;
    if !status.success() {
        eprintln!("Chromium이 비정상 종료되었습니다. {status}");
    }
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

fn main() -> ExitCode {
    let options = Options::parse();
    if options.headless && options.urls.len() != 1 {
        Options::command()
            .error(
                ErrorKind::WrongNumberOfValues,
                "--headless 모드에서는 주소 하나만 지정하세요.",
            )
            .exit();
    }
    match run(options) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
