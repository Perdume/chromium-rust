use crate::{
    Engine, Options,
    engine::{Page, escape},
    home,
    profile::Profile,
    web_url,
};
use std::{
    io,
    sync::{atomic::Ordering, mpsc},
};
use url::Url;
pub const BAR: u32 = 90;
pub const HOME: &str = "rust:newtab";
type Load = Result<(String, String, crate::network::Policy), String>;

struct Tab {
    items: Vec<String>,
    index: usize,
    page: Option<Page>,
    fetch: Option<mpsc::Receiver<Load>>,
    zoom: f32,
}
impl Tab {
    fn new(url: String) -> Self {
        Self {
            items: vec![url],
            index: 0,
            page: None,
            fetch: None,
            zoom: 1.,
        }
    }
    fn url(&self) -> &str {
        &self.items[self.index]
    }
    fn title(&self) -> &str {
        if self.fetch.is_some() {
            return "불러오는 중…";
        }
        self.page
            .as_ref()
            .map(|d| d.title.as_str())
            .unwrap_or_else(|| {
                if self.url() == HOME {
                    "새 탭"
                } else {
                    self.url()
                }
            })
    }
}
#[derive(PartialEq, Clone, Copy)]
enum Focus {
    Address,
    Search,
    Content,
}
pub struct Browser {
    engine: Engine,
    tabs: Vec<Tab>,
    active: usize,
    closed: Vec<String>,
    profile: Profile,
    local: Option<String>,
    toolbar: Option<Page>,
    edit: String,
    focus: Focus,
    selected: bool,
    revision: usize,
    pub dirty: bool,
    pub quit: bool,
}
fn destination(text: &str, provider: usize) -> Option<String> {
    let s = text.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(url) = web_url(s) {
        return Some(url.into());
    }
    let host = s.split(['/', ':', '?']).next()?;
    if !s.contains(char::is_whitespace) && (host.contains('.') || host == "localhost") {
        let scheme = if host == "localhost" || host == "127.0.0.1" {
            "http"
        } else {
            "https"
        };
        if let Ok(url) = web_url(&format!("{scheme}://{s}")) {
            return Some(url.into());
        }
    }
    if s.contains("://") || s.starts_with("javascript:") || s.starts_with("data:") {
        return None;
    }
    let (base, key) = [
        ("https://www.google.com/search", "q"),
        ("https://search.naver.com/search.naver", "query"),
        ("https://www.youtube.com/results", "search_query"),
    ][provider];
    Some(Url::parse_with_params(base, [(key, s)]).ok()?.into())
}
impl Browser {
    pub fn new(mut engine: Engine, opts: Options) -> io::Result<Self> {
        engine.viewport.window_size.1 = opts.height.saturating_sub(BAR).max(1);
        let isolated = opts.temporary
            || opts.file.is_some()
            || (!opts.urls.is_empty() && opts.profile.is_none());
        let profile = Profile::open(opts.profile.as_deref().unwrap_or("default"), isolated)?;
        let local = opts.file.map(crate::blink::decoder::file).transpose()?;
        let mut tabs: Vec<_> = opts
            .urls
            .into_iter()
            .map(|url| Tab::new(url.into()))
            .collect();
        if local.is_some() {
            tabs.push(Tab::new("rust:local".into()));
        }
        if tabs.is_empty() {
            tabs = profile
                .data
                .tabs
                .iter()
                .filter(|url| url.as_str() == HOME || web_url(url).is_ok())
                .cloned()
                .map(Tab::new)
                .collect();
        }
        if tabs.is_empty() {
            tabs.push(Tab::new(HOME.into()))
        }
        let active = profile.data.active.min(tabs.len() - 1);
        let mut app = Self {
            engine,
            tabs,
            active,
            closed: Vec::new(),
            profile,
            local,
            toolbar: None,
            focus: Focus::Content,
            edit: String::new(),
            selected: false,
            revision: 0,
            dirty: true,
            quit: false,
        };
        app.load();
        Ok(app)
    }
    fn current(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn title(&self) -> String {
        format!(
            "{} — Chromium Rust",
            self.current().title().chars().take(80).collect::<String>()
        )
    }
    pub fn save(&mut self) -> io::Result<()> {
        self.profile.data.tabs = self.tabs.iter().map(|t| t.url().to_owned()).collect();
        self.profile.data.active = self.active;
        self.profile.save()
    }
    fn show_home(&mut self) {
        let state = &self.profile.data;
        let markup = home::home(
            (self.focus == Focus::Search).then_some(&self.edit),
            state.dark,
            state.provider,
            &state.bookmarks,
        );
        self.tabs[self.active].page = Some(self.engine.internal(&markup));
    }
    fn load(&mut self) {
        self.dirty = true;
        self.focus = Focus::Content;
        self.tabs[self.active].fetch = None;
        let url = self.current().url().to_owned();
        match url.as_str() {
            HOME => self.show_home(),
            "rust:local" => {
                self.tabs[self.active].page = Some(self.engine.web(
                    "about:blank",
                    self.local.as_deref().unwrap_or(""),
                    self.current().zoom,
                    true,
                    Default::default(),
                ))
            }
            "rust:bookmarks" | "rust:history" => {
                let (name, items) = if url == "rust:bookmarks" {
                    ("북마크", &self.profile.data.bookmarks)
                } else {
                    ("방문 기록", &self.profile.data.history)
                };
                let mut body = format!(
                    "<title>{name}</title><body style='font:16px sans-serif;background:#f1f6ff;color:#18344e;margin:60px auto;width:80%'><h1>{name}</h1>"
                );
                if items.is_empty() {
                    body.push_str("저장한 항목이 없습니다.")
                }
                for (title, url) in items {
                    body.push_str(&format!("<a style='display:block;background:white;padding:18px;margin-bottom:8px;border-radius:12px;color:#175293;text-decoration:none' href='{}'>{}<br><small>{}</small></a>",escape(url),escape(title),escape(url)));
                }
                self.tabs[self.active].page = Some(self.engine.internal(&body));
            }
            _ => {
                let Ok(target) = web_url(&url) else { return };
                let client = self.engine.client.clone();
                let (tx, rx) = mpsc::channel();
                self.tabs[self.active].page = None;
                self.tabs[self.active].fetch = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(client.page(&target));
                });
            }
        }
    }
    pub fn next_script_delay(&self) -> Option<std::time::Duration> {
        self.tabs
            .iter()
            .filter_map(|tab| tab.page.as_ref()?.worker.as_ref()?.delay())
            .chain(
                self.tabs
                    .get(self.active)
                    .and_then(|tab| tab.page.as_ref())
                    .and_then(|p| p.animation_delay()),
            )
            .min()
    }
    pub fn poll(&mut self) {
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            if idx == self.active
                && let Some(page) = tab.page.as_mut()
            {
                self.dirty |= page.poll_animation();
            }
            if let Some(page) = tab.page.as_mut()
                && page.poll_tab(idx == self.active)
            {
                self.dirty |= idx == self.active;
                if let Some((title, _)) = self
                    .profile
                    .data
                    .history
                    .iter_mut()
                    .find(|(_, url)| url == &tab.items[tab.index])
                {
                    *title = page.title.chars().take(150).collect();
                }
            }
            if let Some(Ok(result)) = tab.fetch.as_ref().map(|rx| rx.try_recv()) {
                tab.fetch = None;
                tab.page = Some(match result {
                    Ok((dest, source, policy)) => {
                        let page =
                            self.engine
                                .web(&dest, &source, tab.zoom, idx == self.active, policy);
                        tab.items[tab.index] = dest.clone();
                        let history = &mut self.profile.data.history;
                        history.retain(|(_, url)| url != &dest);
                        history.insert(0, (page.title.chars().take(150).collect(), dest));
                        history.truncate(100);
                        page
                    }
                    Err(e) => self
                        .engine
                        .internal(&home::message("페이지를 열 수 없습니다", &e)),
                });
                self.dirty |= idx == self.active;
            }
        }
        let rev = self
            .engine
            .resources
            .tracker
            .revision
            .load(Ordering::SeqCst);
        if self.revision != rev {
            self.revision = rev;
            self.dirty = true;
        }
    }
    fn navigate(&mut self, url: String) {
        let tab = &mut self.tabs[self.active];
        if tab.url() != url {
            tab.items.truncate(tab.index + 1);
            tab.items.push(url);
            tab.index += 1;
        }
        self.load();
    }
    fn activate(&mut self, idx: usize) {
        self.focus = Focus::Content;
        self.active = idx;
        if self.current().page.is_none() && self.current().fetch.is_none() {
            self.load()
        } else if self.current().url() == HOME {
            self.show_home()
        }
        self.dirty = true;
    }
    fn new_tab(&mut self, url: String) {
        if self.tabs.len() >= 24 {
            return;
        }
        self.tabs.push(Tab::new(url));
        self.activate(self.tabs.len() - 1);
        if self.current().url() == HOME {
            self.action("address")
        }
    }
    fn close(&mut self, idx: usize) {
        let tab = self.tabs.remove(idx);
        self.closed.push(tab.url().to_owned());
        if self.tabs.is_empty() {
            self.quit = true;
            return;
        }
        let next = if idx < self.active {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        self.activate(next);
    }
    pub fn action(&mut self, cmd: &str) {
        self.dirty = true;
        let active = self.active;
        if self.focus == Focus::Search && cmd != "search" {
            self.focus = Focus::Content;
            self.show_home();
        }
        self.focus = Focus::Content;
        match cmd {
            "address" => {
                self.edit = self.current().url().to_owned();
                if self.edit == HOME {
                    self.edit.clear()
                }
                self.focus = Focus::Address;
                self.selected = true;
            }
            "search" => {
                self.edit.clear();
                self.selected = false;
                self.focus = Focus::Search;
                self.show_home();
            }
            "provider" => {
                self.profile.data.provider = (self.profile.data.provider + 1) % 3;
                self.show_home();
            }
            "theme" => {
                self.profile.data.dark ^= true;
                if self.current().url() == HOME {
                    self.show_home()
                }
            }
            "new" => self.new_tab(HOME.into()),
            "close" => self.close(active),
            "undo" => {
                if let Some(url) = self.closed.pop() {
                    self.new_tab(url)
                }
            }
            "next" => self.activate((active + 1) % self.tabs.len()),
            "prev" => self.activate((active + self.tabs.len() - 1) % self.tabs.len()),
            "back" if self.current().index > 0 => {
                self.tabs[active].index -= 1;
                self.load();
            }
            "forward" if self.current().index + 1 < self.current().items.len() => {
                self.tabs[active].index += 1;
                self.load();
            }
            "reload" => self.load(),
            "home" => self.navigate(HOME.into()),
            "history" | "bookmarks" => self.navigate(format!("rust:{cmd}")),
            "star" => {
                let url = self.current().url().to_owned();
                let title = self.current().title().chars().take(150).collect();
                let links = &mut self.profile.data.bookmarks;
                if let Some(i) = links.iter().position(|(_, u)| u == &url) {
                    links.remove(i);
                } else if web_url(&url).is_ok() {
                    links.insert(0, (title, url));
                } else {
                    self.navigate("rust:bookmarks".into());
                }
            }
            "in" | "out" | "reset" => {
                let z = &mut self.tabs[active].zoom;
                *z = match cmd {
                    "in" => (*z + 0.1).min(2.5),
                    "out" => (*z - 0.1).max(0.5),
                    _ => 1.,
                };
            }
            _ => {
                if let Some((action, index)) = cmd.split_once(':')
                    && let Ok(i) = index.parse::<usize>()
                    && i < self.tabs.len()
                {
                    if action == "tab" {
                        self.activate(i)
                    } else if action == "close" {
                        self.close(i)
                    }
                } else if web_url(cmd).is_ok() {
                    self.navigate(cmd.into())
                }
            }
        }
    }
    pub fn click(&mut self, x: f32, y: f32, middle: bool) {
        let cmd = if y < BAR as f32 {
            self.toolbar.as_mut().and_then(|p| p.click(x, y))
        } else {
            self.tabs[self.active]
                .page
                .as_mut()
                .and_then(|p| p.click(x, y - BAR as f32))
        };
        if let Some(cmd) = cmd {
            if middle && web_url(&cmd).is_ok() {
                self.new_tab(cmd)
            } else if middle && cmd.starts_with("tab:") {
                self.action(&cmd.replace("tab:", "close:"))
            } else {
                self.action(&cmd)
            }
        } else {
            self.action("blur")
        }
    }
    pub fn scroll(&mut self, amount: f64) {
        if let Some(page) = self.tabs[self.active].page.as_mut() {
            page.doc.scroll_viewport_by(0., amount);
            self.dirty = true;
        }
    }
    pub fn input(&mut self, text: &str) {
        if self.focus == Focus::Content {
            if let Some(page) = self.tabs[self.active].page.as_mut()
                && let Some(id) = page.doc.get_focussed_node_id()
            {
                page.doc
                    .with_text_input(id, |mut d| d.insert_or_replace_selection(text));
                self.dirty = true;
            }
            return;
        }
        if self.selected {
            self.edit.clear();
            self.selected = false;
        }
        if self.edit.len() < 8192 {
            self.edit
                .extend(text.chars().filter(|c| !c.is_control()).take(4096));
        }
        if self.focus == Focus::Search {
            self.show_home()
        }
        self.dirty = true;
    }
    pub fn key(&mut self, key: xkeysym::Keysym, ctrl: bool, shift: bool, alt: bool) {
        use xkeysym::Keysym as K;
        if self.focus == Focus::Content
            && !alt
            && (!ctrl || key == K::a)
            && !matches!(key, K::F5 | K::Escape)
            && let Some(page) = self.tabs[self.active].page.as_mut()
            && page.doc.get_focussed_node_id().is_some()
        {
            if let Some(url) = page.input_key(key, ctrl) {
                self.navigate(url);
            }
            self.dirty = true;
            return;
        }
        if ctrl {
            let ch = key.key_char().unwrap_or(' ').to_ascii_lowercase();
            match ch {
                'l' => self.action("address"),
                't' => self.action(if shift { "undo" } else { "new" }),
                'r' => self.action("reload"),
                'w' => self.action("close"),
                'd' => self.action("star"),
                'h' => self.action("history"),
                'b' => self.action("bookmarks"),
                'a' => {
                    self.selected = true;
                    self.dirty = true;
                }
                '+' | '=' => self.action("in"),
                '-' => self.action("out"),
                '0' => self.action("reset"),
                '1'..='9' => self.activate((ch as usize - '1' as usize).min(self.tabs.len() - 1)),
                _ if key == K::Tab || key == K::ISO_Left_Tab => {
                    self.action(if shift { "prev" } else { "next" })
                }
                _ => {}
            }
        } else if alt {
            match key {
                K::Left => self.action("back"),
                K::Right => self.action("forward"),
                K::Home => self.action("home"),
                _ => {}
            }
        } else {
            match key {
                K::Escape => self.action("blur"),
                K::F5 => self.action("reload"),
                K::Return | K::KP_Enter if self.focus != Focus::Content => {
                    if let Some(url) = destination(&self.edit, self.profile.data.provider) {
                        self.navigate(url)
                    }
                }
                K::BackSpace if self.focus != Focus::Content => {
                    if !self.selected {
                        self.edit.pop();
                    }
                    self.input("");
                }
                K::Page_Down => self.scroll(-480.),
                K::Page_Up => self.scroll(480.),
                K::Up => self.scroll(65.),
                K::Down => self.scroll(-65.),
                _ => {
                    if let Some(c) = key.key_char()
                        && !c.is_control()
                    {
                        self.input(&c.to_string())
                    }
                }
            }
        }
    }
    pub fn draw(&mut self, w: u32, h: u32) -> Vec<u8> {
        let titles: Vec<_> = self.tabs.iter().map(|t| t.title()).collect();
        let current = self.current();
        let address = if self.focus == Focus::Address {
            &self.edit
        } else if current.url() == HOME {
            ""
        } else {
            current.url()
        };
        let starred = self
            .profile
            .data
            .bookmarks
            .iter()
            .any(|(_, url)| url == current.url());
        let markup = crate::toolbar::markup(
            &titles,
            self.active,
            address,
            self.focus == Focus::Address,
            self.selected,
            starred,
            self.profile.data.dark,
        );
        let mut bar = self.engine.internal(&markup);
        let mut frame = bar.render(w, BAR, 1.);
        self.toolbar = Some(bar);
        let tab = &mut self.tabs[self.active];
        let height = h.saturating_sub(BAR).max(1);
        self.engine.viewport.window_size = (w, height);
        if let Some(page) = &mut tab.page {
            frame.extend(page.render(w, height, tab.zoom));
        } else {
            frame.resize((w * h * 4) as usize, 255);
        }
        self.dirty = false;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_or_search() {
        assert_eq!(
            destination("localhost:5000", 0).unwrap(),
            "http://localhost:5000/"
        );
        assert_eq!(
            destination("example.org", 1).unwrap(),
            "https://example.org/"
        );
        let url = Url::parse(&destination("한글 & Rust", 0).unwrap()).unwrap();
        assert_eq!(url.query_pairs().next().unwrap().1, "한글 & Rust");
        assert!(destination("javascript:alert(1)", 0).is_none());
    }
    #[test]
    fn animation_only_wakes_the_visible_tab() {
        let opts = <Options as clap::Parser>::parse_from(["app", "--temporary", "--no-script"]);
        let mut app = Browser::new(Engine::new(&opts), opts).unwrap();
        app.local=Some("<style>@keyframes move{from{width:10px}to{width:110px}}div{animation:move 1s infinite linear}</style><div>move</div>".into());
        app.new_tab("rust:local".into());
        app.draw(640, 480);
        assert!(app.next_script_delay().is_some());
        app.action("new");
        app.poll();
        assert!(app.next_script_delay().is_none());
        app.action("prev");
        app.dirty = false;
        std::thread::sleep(std::time::Duration::from_millis(24));
        app.poll();
        assert!(app.dirty);
        app.action("close");
        assert!(app.next_script_delay().is_none());
    }

    #[test]
    fn inactive_tab_suspends_frames_until_reactivated() {
        use std::time::{Duration, Instant};
        let opts = <Options as clap::Parser>::parse_from(["app", "--temporary"]);
        let mut app = Browser::new(Engine::new(&opts), opts).unwrap();
        app.local = Some(r#"<title>start</title><script>
            document.addEventListener('visibilitychange', () => document.title += '/' + document.visibilityState);
            requestAnimationFrame(() => document.title += '/frame');
        </script>"#.into());
        app.new_tab("rust:local".into());
        app.action("new");
        app.poll();
        std::thread::sleep(Duration::from_millis(45));
        app.poll();
        assert_eq!(app.tabs[1].title(), "start/hidden");
        assert!(app.next_script_delay().is_none());
        app.action("prev");
        let start = Instant::now();
        while !app.current().title().ends_with("/frame") {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "{}",
                app.current().title()
            );
            app.poll();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.current().title(), "start/hidden/visible/frame");
        assert!(app.next_script_delay().is_none());
    }

    #[test]
    fn live_timers_end_on_navigation_and_tab_close() {
        use std::time::{Duration, Instant};
        let opts = <Options as clap::Parser>::parse_from(["app", "--temporary"]);
        let mut app = Browser::new(Engine::new(&opts), opts).unwrap();
        app.local = Some(
            r#"<title>start</title><p id="p">before</p>
            <script>setTimeout(() => {
                document.title = 'ok';
                document.querySelector('#p').textContent = 'after';
            }, 5);
            setInterval(() => { document.title = 'unexpected'; }, 60000);</script>"#
                .into(),
        );
        let pid = |app: &Browser| {
            app.current()
                .page
                .as_ref()
                .unwrap()
                .worker
                .as_ref()
                .unwrap()
                .pid()
        };
        let running = |pid| std::path::Path::new(&format!("/proc/{pid}")).exists();
        app.new_tab("rust:local".into());
        let first = pid(&app);
        app.new_tab("rust:local".into());
        let second = pid(&app);
        assert_ne!(first, second);
        let start = Instant::now();
        while app.tabs[1..].iter().any(|tab| tab.title() != "ok") {
            assert!(start.elapsed() < Duration::from_secs(3));
            app.poll();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            app.current()
                .page
                .as_ref()
                .unwrap()
                .text()
                .contains("after")
        );
        assert!(app.next_script_delay().is_some());
        app.action("history");
        assert!(!running(second));
        assert!(running(first));
        app.action("close");
        assert_eq!(pid(&app), first);
        app.action("close");
        assert!(!running(first));
        assert!(app.next_script_delay().is_none());
    }

    #[test]
    fn tabs_restore_and_address_input() {
        let options = <Options as clap::Parser>::parse_from(["app", "--temporary"]);
        let mut app = Browser::new(Engine::new(&options), options).unwrap();
        app.action("new");
        assert_eq!(app.active, 1);
        app.input("rust");
        assert_eq!(app.edit, "rust");
        app.action("history");
        app.action("back");
        assert_eq!(app.current().url(), HOME);
        app.action("forward");
        assert_eq!(app.current().url(), "rust:history");
        app.action("close");
        assert_eq!(app.active, 0);
        app.action("undo");
        assert_eq!(app.current().url(), "rust:history");
    }
}
