mod blink;
mod browser;
mod engine;
mod home;
mod landscape;
mod network;
mod profile;
mod script;
mod skia;
mod toolbar;
mod window;
use blitz_traits::shell::Viewport;
use clap::Parser;
use engine::Page;
use network::{Client, Resources};
use parley::FontContext;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use url::Url;

#[derive(Parser)]
#[command(version, about = "독립 Rust 브라우저 • Linux X11")]
struct Options {
    /// 창 없이 렌더링하고 제목과 문서 텍스트를 출력합니다.
    #[arg(long)]
    headless: bool,
    /// 문서 영역을 PNG 파일에 그린 뒤 종료합니다.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// 헤드리스 출력 전 가상 타이머와 애니메이션 프레임을 진행할 밀리초 수 (기본값 0).
    #[arg(long, value_name = "MS")]
    virtual_time_budget: Option<u32>,
    /// 로컬 HTML 파일을 임시 프로필로 엽니다.
    #[arg(long)]
    file: Option<PathBuf>,
    /// 창을 닫은 뒤에 세션과 방문 기록을 저장하지 않습니다.
    #[arg(long, conflicts_with = "profile")]
    temporary: bool,
    /// 별도 저장 프로필을 선택합니다.
    #[arg(long)]
    profile: Option<String>,
    /// 페이지의 JavaScript 로드와 실행을 끕니다.
    #[arg(long)]
    no_script: bool,
    #[arg(long,default_value_t=1280,value_parser=clap::value_parser!(u32).range(320..=4096))]
    width: u32,
    #[arg(long,default_value_t=800,value_parser=clap::value_parser!(u32).range(240..=4096))]
    height: u32,
    /// 페이지의 CSS 픽셀당 물리 픽셀 수 (0.5~4).
    #[arg(long,default_value_t=1.0,value_parser=parse_scale)]
    device_scale_factor: f32,
    #[arg(value_parser=web_url)]
    urls: Vec<Url>,
}
fn parse_scale(value: &str) -> Result<f32, String> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| (0.5..=4.).contains(v))
        .ok_or_else(|| "배율은 0.5~4 사이여야 합니다.".into())
}
fn web_url(s: &str) -> Result<Url, String> {
    let url = Url::parse(s).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("HTTP(S) 주소가 필요합니다.".into());
    }
    Ok(url)
}
struct Engine {
    viewport: Viewport,
    fonts: FontContext,
    client: Client,
    resources: Arc<Resources>,
    scripts: script::Mode,
}
impl Engine {
    fn new(opts: &Options) -> Self {
        let client = Client::new();
        let resources = client.resources();
        Self {
            fonts: engine::fonts(),
            client,
            resources,
            scripts: if opts.no_script {
                script::Mode::Disabled
            } else if opts.headless || opts.screenshot.is_some() {
                script::Mode::Virtual
            } else {
                script::Mode::Live
            },
            viewport: Viewport::new(
                opts.width,
                opts.height,
                opts.device_scale_factor,
                Default::default(),
            ),
        }
    }
    fn internal(&self, markup: &str) -> Page {
        Page::parse(
            markup,
            "about:blank",
            &self.fonts,
            None,
            script::Mode::Disabled,
            Viewport::new(1200, 720, 1., Default::default()),
            Default::default(),
        )
    }
    fn web(
        &self,
        url: &str,
        source: &str,
        zoom: f32,
        visible: bool,
        policy: network::Policy,
    ) -> Page {
        let mut viewport = self.viewport.clone();
        viewport.zoom = zoom;
        Page::parse(
            source,
            url,
            &self.fonts,
            Some(self.resources.clone()),
            if self.scripts == script::Mode::Live && !visible {
                script::Mode::Background
            } else {
                self.scripts
            },
            viewport,
            policy,
        )
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let opts = Options::parse();
    if opts.virtual_time_budget.is_some() && !opts.headless && opts.screenshot.is_none() {
        return Err(
            "--virtual-time-budget은 --headless 또는 --screenshot과 함께 사용하세요.".into(),
        );
    }
    let engine = Engine::new(&opts);
    if opts.headless || opts.screenshot.is_some() {
        headless(&engine, opts)
    } else {
        let (w, h) = (opts.width, opts.height);
        window::run(browser::Browser::new(engine, opts)?, w, h)
    }
}
fn headless(engine: &Engine, opts: Options) -> Result<(), Box<dyn std::error::Error>> {
    if opts.urls.len() + usize::from(opts.file.is_some()) > 1 {
        return Err("한 번에 한 페이지만 렌더링할 수 있습니다.".into());
    }
    let mut page = if let Some(path) = opts.file {
        engine.web(
            "about:blank",
            &blink::decoder::file(path)?,
            1.,
            true,
            Default::default(),
        )
    } else if let Some(url) = opts.urls.first() {
        let (dest, source, policy) = engine.client.page(url)?;
        engine.web(&dest, &source, 1., true, policy)
    } else {
        engine.internal(&home::home(None, false, 0, &[]))
    };
    let start = Instant::now();
    for _ in 0..10 {
        page.resolve();
        while (page.module_pending()
            || script::fetching(&page)
            || engine.resources.tracker.pending.load(Ordering::SeqCst) != 0)
            && start.elapsed() < Duration::from_secs(15)
        {
            page.poll_scripts();
            std::thread::sleep(Duration::from_millis(10));
        }
        page.poll_scripts();
        let revision = engine.resources.tracker.revision.load(Ordering::SeqCst);
        page.resolve();
        if page.poll_scripts() {
            continue;
        }
        if !page.module_pending()
            && !script::fetching(&page)
            && engine.resources.tracker.pending.load(Ordering::SeqCst) == 0
            && revision == engine.resources.tracker.revision.load(Ordering::SeqCst)
        {
            break;
        }
    }
    // Timer callbacks and network responses can start more loads. The
    // virtual budget is an absolute deadline for this document.
    loop {
        if script::pump(&mut page, opts.virtual_time_budget.unwrap_or(0))? {
            // Start effects introduced by the last callback at its timestamp,
            // before moving on to the requested capture time.
            page.resolve();
        }
        if !page.module_pending() && !script::fetching(&page) {
            break;
        }
        while page.module_pending() || script::fetching(&page) {
            if start.elapsed() >= Duration::from_secs(15) {
                return Err("script resource load timed out".into());
            }
            page.poll_scripts();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    // CSS-only documents may have no timers or even no script worker.
    // Sample at the requested absolute deadline after the initial layout.
    if let Some(ms) = opts.virtual_time_budget {
        page.advance_frame(Duration::from_millis(u64::from(ms)));
    }
    let rgba = page.render(opts.width, opts.height, 1.);
    println!("{}\n{}", page.title, page.text());
    if let Some(path) = opts.screenshot {
        let mut enc = png::Encoder::new(std::fs::File::create(path)?, opts.width, opts.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&rgba)?;
    }
    Ok(())
}
