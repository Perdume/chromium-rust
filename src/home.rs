use crate::engine::escape;
use crate::landscape::LAKE;

fn logo(size: u32) -> String {
    include_str!("../ui/icon.svg").replacen(
        "<svg ",
        &format!("<svg width='{size}' height='{size}' "),
        1,
    )
}

pub fn home(
    query: Option<&str>,
    dark: bool,
    provider: usize,
    bookmarks: &[(String, String)],
) -> String {
    let (sky, ink, circle) = if dark {
        ("#202124", "#e3e7ee", "#414650")
    } else {
        ("#e1efff", "#163b62", "#fff")
    };
    let wallpaper = if dark {
        String::new()
    } else {
        LAKE.replacen("<svg ", "<svg width='100%' height='100%' ", 1)
    };
    let mut links = String::new();
    let defaults = [
        (
            "YouTube",
            "https://www.youtube.com/",
            "#e62733",
            "<svg width='24' height='24' viewBox='0 0 24 24' stroke='none'><rect x='0' y='4' width='24' height='16' rx='5' fill='#f03'/><path fill='white' d='M10 8v8l7-4Z'/></svg>",
        ),
        (
            "GitHub",
            "https://github.com/",
            "#202124",
            "<svg width='24' height='24' viewBox='0 0 24 24' stroke='none'><circle cx='12' cy='12' r='11.7' fill='#202124'/><path fill='white' d='M9 24v-3c-3.8 1.3-4.7-2.4-5.8-2.9-1.5-1 .4-1 1-.6 1.7.7 1.4 3 4.9 1.8q0-1 .8-1.8C3.3 16.7 3 10.7 5.4 8Q5 6.4 5.7 4.8 7 4.5 9 6a12 12 0 0 1 6 0q2-1.5 3.3-1.2.7 1.6.3 3.2c2.4 2.7 2.1 8.7-4.5 9.5q.9.8.9 2.3V24Z'/></svg>",
        ),
        (
            "Gmail",
            "https://mail.google.com/",
            "#e04034",
            "<svg width='24' height='24' viewBox='0 0 24 24' fill='none' stroke-width='4.2' stroke-linejoin='round'><path stroke='#4285f4' d='M2.4 21V6'/><path stroke='#34a853' d='M21.6 21V6'/><path stroke='#ea4335' d='M2.4 5.5 12 13l9.6-7.5'/></svg>",
        ),
        (
            "네이버",
            "https://www.naver.com/",
            "#00ad58",
            "<svg width='24' height='24' viewBox='0 0 24 24' stroke='none'><rect width='24' height='24' rx='6' fill='#03c75a'/><path fill='#fff' d='M5.5 5.5h4.3l4.4 6.6V5.5h4.3v13h-4.3L9.8 12v6.5H5.5Z'/></svg>",
        ),
        ("위키백과", "https://ko.wikipedia.org/", "#283e68", "W"),
    ];
    for (name, url, color, mark) in defaults {
        links.push_str(&format!("<div class='tile' data-action='{url}'><div class='badge' style='color:{color}'>{mark}</div>{name}</div>"));
    }
    links.push_str("<div class='tile' data-action='bookmarks'><div class='badge' style='color:#21599b'>☆</div>북마크</div>");
    let extra: String = bookmarks
        .iter()
        .take(4)
        .map(|(name, url)| {
            format!(
                "<a href='{}'>{}</a>",
                escape(url),
                escape(&name.chars().take(18).collect::<String>())
            )
        })
        .collect();
    let label = ["Google", "네이버", "YouTube"][provider];
    let text = query
        .map(|s| format!("{}│", escape(s)))
        .unwrap_or_else(|| format!("{label} 검색 또는 URL 입력"));
    let brand = logo(74);
    let theme = if dark {
        "밝은 테마"
    } else {
        "어두운 테마"
    };
    format!(
        r#"<html lang="ko"><head><title>새 탭</title><style>
    *{{box-sizing:border-box}}body{{margin:0;color:{ink};font-family:sans-serif;background:{sky};height:100vh;overflow:hidden}}
    .lake{{position:absolute;width:100%;bottom:0;height:50vh}}
    .center{{position:relative;display:flex;align-items:center;flex-direction:column;padding-top:18vh}}
    .brand{{display:flex;align-items:center;font-size:70px;font-weight:700;letter-spacing:-3px;gap:16px}}
    .search{{display:flex;align-items:center;gap:16px;margin-top:32px;padding:0 22px;color:#516279;background:white;width:610px;max-width:91vw;height:54px;border-radius:28px;box-shadow:0 2px 9px #19386033}}
    .q{{flex:1;white-space:nowrap;overflow:hidden;font-size:16px}}.engine{{color:#1c65cb;font-weight:bold}}
    .row{{display:flex;gap:4px;margin-top:28px}}.tile{{width:94px;display:flex;flex-direction:column;align-items:center;gap:12px;font-size:13px;padding:10px;border-radius:14px}}
    .tile:hover{{background:#8daed833}}.badge{{width:48px;height:48px;background:white;display:flex;justify-content:center;align-items:center;border-radius:24px;font-size:20px;font-weight:bold}}
    .theme{{position:absolute;bottom:18px;right:18px;border-radius:20px;background:{circle};padding:10px 20px;font-size:13px}}
    a{{color:{ink};text-decoration:none;margin-left:18px;font-size:14px}}
    @media(max-width:680px){{.brand{{font-size:42px}}.tile{{width:15vw;font-size:11px}}.badge{{width:36px;height:36px}}}}
    @media(max-height:650px){{.center{{padding-top:6vh}}.lake{{height:34vh}}}}
    </style></head><body><div class='lake'>{wallpaper}</div>
    <div style='position:absolute;right:32px;top:22px;display:flex;gap:14px'><a href='https://mail.google.com/'>Gmail</a><a href='https://www.google.com/imghp'>이미지</a></div>
    <div class='center'><div class='brand'>{brand}<span>Chromium</span></div>
    <div class='search' data-action='search'><svg width='21' height='21' viewBox='0 0 24 24' stroke='currentColor' stroke-width='2' fill='none'><circle cx='10' cy='10' r='6.5'/><path d='M15 15L21 21'/></svg><div class='q'>{text}</div><div data-action='provider' class='engine'>{label} ﹀</div></div>
    <div class='row'>{links}</div><div style='display:flex;margin-top:8px'>{extra}</div></div>
    <div class='theme' data-action='theme'>{theme}</div></body></html>"#
    )
}

pub fn message(title: &str, detail: &str) -> String {
    let title = escape(title);
    format!(
        "<title>{title}</title><body style='margin:12vh 15%;font:18px sans-serif;color:#283954'><h1>{title}</h1><p>{}</p><div data-action='reload' style='color:#1765c6'>다시 시도</div></body>",
        escape(detail)
    )
}
