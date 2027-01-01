use crate::engine::escape;
fn icon(cmd: &str, path: &str) -> String {
    format!(
        "<div class='button' data-action='{cmd}'><svg width='19' height='19' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-linecap='round' stroke-linejoin='round' stroke-width='2'><path d='{path}'/></svg></div>"
    )
}
pub fn markup(
    titles: &[&str],
    current: usize,
    value: &str,
    focused: bool,
    selected: bool,
    starred: bool,
    dark: bool,
) -> String {
    let (top, bar, field, text) = if dark {
        ("#202124", "#35363a", "#24262b", "#eef0f6")
    } else {
        ("#d2e3fa", "#ffffff", "#edf2fa", "#253442")
    };
    let tabs:String=titles.iter().enumerate().map(|(i,title)|{
        let name=escape(&title.chars().take(32).collect::<String>());
        let active=if i==current{"active"}else{""};
        let badge=include_str!("../ui/icon.svg").replacen("<svg ","<svg width='16' height='16' ",1);
        format!("<div class='tab {active}' data-action='tab:{i}'>{badge}<div class='name'>{name}</div><div class='x' data-action='close:{i}'>×</div></div>")
    }).collect();
    let back = icon("back", "M20 12H4 M11 5L4 12L11 19");
    let forward = icon("forward", "M4 12H20M13 5L20 12L13 19");
    let reload = icon("reload", "M20 10A8 8 0 1 0 19 16M20 4V10H14");
    let home = icon("home", "M3 11L12 3L21 11M5 10V21H10V14H14V21H19V10");
    let plus = icon("new", "M12 5V19M5 12H19");
    let history = icon("history", "M3 5V10H8M4 9A9 9 0 1 1 4 16M12 7V12L16 14");
    let bookmarks = icon("bookmarks", "M6 4H18V21L12 17L6 21Z");
    let address = if !focused && value.is_empty() {
        "검색 또는 URL 입력".to_string()
    } else {
        escape(value)
    };
    let accent = if focused { "#1967d2" } else { "transparent" };
    let selection = if selected && focused {
        "#abcaff"
    } else {
        "transparent"
    };
    let caret = if focused && !selected || focused && value.is_empty() {
        "│"
    } else {
        ""
    };
    let star = if starred { "★" } else { "☆" };
    format!(
        r#"<style>
      *{{box-sizing:border-box}}
      body{{margin:0;background:{bar};color:{text};font:14px sans-serif}}
      .row,.tab,.button,.x,.address,.star{{display:flex;align-items:center}}
      .row{{padding:0 9px;gap:3px}}
      .top{{height:41px;background:{top};padding-top:5px;gap:6px}}
      .tab{{background:transparent;flex:0 1 232px;min-width:24px;height:36px;border-radius:13px 13px 0 0;gap:9px;padding:0 10px 0 14px;overflow:hidden}}
      .active{{background:{bar}}}
      .name,.url{{flex:1;white-space:nowrap;overflow:hidden}}
      .x,.button,.star{{justify-content:center;border-radius:50%;flex-shrink:0}}
      .x{{width:22px;height:22px;font-size:18px}}
      .button,.star{{width:34px;height:34px}}.star{{font-size:19px}}
      .bottom{{height:49px;border-bottom:1px solid #7d8a9f44}}
      .address{{flex:1;background:{field};border:2px solid {accent};height:36px;border-radius:24px;margin:0 6px;padding:0 3px 0 13px;gap:10px;min-width:60px}}
      .highlight{{background:{selection}}}
      .button:hover,.x:hover,.star:hover{{background:#849abe33}}
    </style><div class='row top'>{tabs}{plus}</div><div class='row bottom'>{back}{forward}{reload}{home}
      <div class='address' data-action='address'><svg width='17' height='17' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2'><circle cx='10' cy='10' r='7'/><path d='M15 15L21 21'/></svg>
      <div class='url'><span class='highlight'>{address}</span>{caret}</div><div class='star' data-action='star'>{star}</div></div>{history}{bookmarks}</div>"#
    )
}
