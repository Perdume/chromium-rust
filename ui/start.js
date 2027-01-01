'use strict';
const $ = selector => document.querySelector(selector);
const providers = {
  google: ['Google', 'https://www.google.com/search?q='],
  naver: ['네이버', 'https://search.naver.com/search.naver?query='],
  youtube: ['YouTube', 'https://www.youtube.com/results?search_query=']
};
const themes = {lake:'산과 호수', white:'화이트', blue:'블루', sage:'세이지', night:'어두운 테마'};
const defaults = [
  ['YouTube', 'https://www.youtube.com/'],
  ['GitHub', 'https://github.com/'],
  ['Gmail', 'https://mail.google.com/'],
  ['네이버', 'https://www.naver.com/'],
  ['위키백과', 'https://ko.wikipedia.org/']
];
const brands = new Map([['youtube.com','youtube'],['github.com','github'],
  ['mail.google.com','gmail'],['naver.com','naver'],['google.com','google']]);
const key = 'chromium-rust.home.v1';
const maxLinks = 10;
const query = $('#query');
let state, editing, timer;

function webAddress(raw) {
  const text = raw.trim();
  if (!text || /[\r\n\t]/.test(text)) return null;
  const explicit = /^https?:\/\//i.test(text);
  const local = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\])(:\d+)?([/?#]|$)/i.test(text);
  if (!explicit && !local && !/^[^\s:/?#@]+\.[^\s:/?#@]+(:\d+)?([/?#]|$)/.test(text)) return null;
  try {
    const url = new URL(explicit ? text : (local ? 'http://' : 'https://') + text);
    if (url.username || url.password || !['https:', 'http:'].includes(url.protocol)) return null;
    return url;
  } catch { return null; }
}

function read() {
  let saved;
  try { saved = JSON.parse(localStorage.getItem(key)); } catch {}
  const links = saved?.links;
  return {
    theme: Object.hasOwn(themes, saved?.theme) ? saved.theme : 'lake',
    provider: Object.hasOwn(providers, saved?.provider) ? saved.provider : 'google',
    show: saved?.show !== false,
    links: Array.isArray(links) ? links.filter(link => Array.isArray(link)
      && typeof link[0] === 'string' && typeof link[1] === 'string'
      && webAddress(link[1])).slice(0, maxLinks) : defaults.slice()
  };
}

function save() {
  try { localStorage.setItem(key, JSON.stringify(state)); }
  catch { notify('이 브라우저에서 설정을 저장할 수 없습니다.'); }
  render();
}

function notify(text, undo) {
  clearTimeout(timer);
  $('#notice span').textContent = text;
  $('#undo').hidden = !undo;
  $('#undo').onclick = () => { $('#notice').hidden = true; undo(); };
  $('#notice').hidden = false;
  timer = setTimeout(() => { $('#notice').hidden = true; }, 6500);
}

function icon(id) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns,'svg');
  const use = document.createElementNS(ns,'use');
  use.setAttribute('href', '#' + id);
  svg.setAttribute('aria-hidden','true');
  svg.append(use);
  return svg;
}

$('#search').onsubmit = event => {
  event.preventDefault();
  const term = query.value.trim();
  if (!term) return;
  const url = webAddress(term);
  if (!url && /^[a-z][\w+.-]*:\S/i.test(term)) {
    notify('HTTP 또는 HTTPS 주소를 입력하세요.');
    return;
  }
  location.assign(url?.href ?? providers[state.provider][1] + encodeURIComponent(term));
};
query.oninput = () => { $('#clear').hidden = !query.value; };
$('#clear').onclick = () => { query.value = ''; query.oninput(); query.focus(); };
for (const [id, [label]] of Object.entries(providers)) {
  const button = document.createElement('button');
  button.type = 'button';
  button.dataset.provider = id;
  button.append(icon(id), label);
  button.onclick = () => {
    state.provider = id;
    $('#engines').hidePopover();
    save();
    query.focus();
  };
  $('#engines').append(button);
}

function edit(index) {
  editing = index;
  const entry = state.links[index];
  $('#editor-title').textContent = entry ? '바로가기 수정' : '바로가기 추가';
  $('#remove').hidden = !entry;
  $('#name').value = entry?.[0] ?? '';
  $('#url').value = entry?.[1] ?? '';
  $('#url').setCustomValidity('');
  $('#editor').showModal();
  $('#name').select();
}
$('#url').oninput = () => $('#url').setCustomValidity('');
$('#edit').onsubmit = event => {
  event.preventDefault();
  const url = webAddress($('#url').value);
  const name = $('#name').value.trim();
  if (!name) { $('#name').focus(); return; }
  if (!url) {
    $('#url').setCustomValidity('올바른 HTTP 또는 HTTPS 주소를 입력하세요.');
    $('#url').reportValidity();
    return;
  }
  state.links[editing] = [name, url.href];
  $('#editor').close();
  save();
};
$('#remove').onclick = () => {
  const index = editing;
  const [entry] = state.links.splice(index, 1);
  $('#editor').close();
  save();
  notify('바로가기를 삭제했습니다.', () => {
    if (state.links.length < maxLinks) { state.links.splice(index, 0, entry); save(); }
  });
};

function tile(entry, index) {
  const container = document.createElement('div');
  container.className = 'tile';
  const target = document.createElement(entry ? 'a' : 'button');
  const badge = document.createElement('span');
  badge.className = 'badge';
  const label = document.createElement('span');
  label.textContent = entry?.[0] ?? '바로가기 추가';
  target.append(badge, label);
  container.append(target);
  if (entry) {
    const url = webAddress(entry[1]);
    target.href = url.href;
    target.title = entry[0];
    const host = url.hostname.replace(/^www\./,'');
    const brand = brands.get(host);
    badge.append(brand ? icon(brand) : host.endsWith('.wikipedia.org') ? 'W' : Array.from(entry[0])[0]?.toUpperCase() ?? '');
    const more = document.createElement('button');
    more.className = 'round more';
    more.title = entry[0] + ' 수정';
    more.setAttribute('aria-label',more.title);
    more.append(icon('dots'));
    more.onclick = () => edit(index);
    container.append(more);
  } else {
    badge.append(icon('plus'));
    target.className = 'add';
    target.onclick = () => edit(index);
  }
  return container;
}

for (const [id, label] of Object.entries(themes)) {
  const button = document.createElement('button');
  button.id = id;
  button.title = label;
  button.setAttribute('aria-label', label);
  button.onclick = () => { state.theme = id; save(); };
  $('#themes').append(button);
}
$('#customize').onclick = () => $('#settings').showModal();
document.querySelectorAll('.close').forEach(b => b.onclick = () => b.closest('dialog').close());
$('#show-links').onchange = event => { state.show = event.target.checked; save(); };

function render() {
  document.body.dataset.theme = state.theme;
  for (const button of $('#themes').children) button.setAttribute('aria-pressed',button.id === state.theme);
  for (const button of $('#engines').children) button.setAttribute('aria-pressed',button.dataset.provider === state.provider);
  $('#engine span').replaceChildren(icon(state.provider));
  query.placeholder = providers[state.provider][0] + ' 검색 또는 URL 입력';
  $('#show-links').checked = state.show;
  $('#shortcuts').hidden = !state.show;
  const tiles = state.links.map(tile);
  if (tiles.length < maxLinks) tiles.push(tile(null, tiles.length));
  $('#shortcuts').replaceChildren(...tiles);
}
window.addEventListener('storage', () => {
  $('#editor').close();
  $('#notice').hidden = true;
  state = read();
  render();
});
state = read();
render();
