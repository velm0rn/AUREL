// The pages AUREL shows itself: history, bookmarks, clear data and settings.
import { el, flip, host, icon, label, rise, send } from '/shared.js';

const sheet = document.getElementById('sheet');
const title = document.getElementById('sheet-title');
const body = document.getElementById('sheet-body');
const TITLES = { history: 'History', bookmarks: 'Bookmarks', clear: 'Clear data', settings: 'Settings' };
const EMPTY = { history: 'Pages you visit appear here', bookmarks: 'Press the star in the address bar to save a page' };
let open = null;
let state = {};
let library = { history: [], bookmarks: [] };
let query = '';

const close = () => send('sheet', { name: null });
document.getElementById('sheet-close').onclick = close;
addEventListener('keydown', (e) => { if (e.key === 'Escape' && open) close(); });

export function openSheet(name, now) {
  open = name;
  state = now;
  query = '';
  title.textContent = TITLES[name];
  body.replaceChildren(...VIEWS[name]());
  body.scrollTop = 0;
  sheet.hidden = false;
  sheet.focus();
  rise([sheet.firstElementChild, ...body.children]);
}

export function closeSheet() {
  open = null;
  sheet.hidden = true;
}

export function setLibrary(data) {
  library = data;
  if (open === 'history' || open === 'bookmarks') drawList();
}

export function updateSheet(now) {
  state = now;
  if (open !== 'settings') return;
  for (const b of body.querySelectorAll('[data-engine]')) mark(b, b.dataset.engine === state.engine.id);
  for (const b of body.querySelectorAll('[data-theme-choice]')) b.setAttribute('aria-pressed', b.dataset.themeChoice === state.theme);
}

// ---- History and bookmarks ----

let rows = new Map();

function makeRow(page) {
  const remove = el('button', { className: 'icon', title: 'Remove' }, icon('close'));
  remove.setAttribute('aria-label', `Remove ${label(page)}`);
  remove.onclick = () => send(open === 'history' ? 'removeVisit' : 'removeBookmark', { url: page.url });
  const link = el('button', { className: 'link', title: page.url, onclick: () => send('navigate', { input: page.url }) },
    el('span', { className: 'title' }, label(page)), el('small', { className: 'title' }, host(page.url)));
  return el('div', { className: 'row' }, link, remove);
}

function drawList(list = body.querySelector('.list')) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const pages = library[open].filter((p) => words.every((w) => `${p.title} ${p.url}`.toLowerCase().includes(w)));
  const next = new Map(pages.map((p) => [p.url, rows.get(p.url) ?? makeRow(p)]));
  flip([...rows.values()].slice(0, 40), () => list.replaceChildren(...next.values()));
  rows = next;
  if (!pages.length) list.append(el('p', { className: 'empty' }, words.length ? `No results for “${query}”` : EMPTY[open]));
}

function list() {
  rows = new Map();
  const input = el('input', { type: 'text', placeholder: 'Search', spellcheck: false, oninput() { query = this.value; drawList(); } });
  input.setAttribute('aria-label', `Search ${open}`);
  const find = el('div', { className: 'find' }, el('div', { className: 'field' }, icon('search'), input));
  if (open === 'history') find.append(el('button', { className: 'button', onclick: () => send('sheet', { name: 'clear' }) }, 'Clear data'));
  const holder = el('div', { className: 'list' });
  drawList(holder);
  setTimeout(() => input.focus());
  return [find, holder];
}

// ---- Clear data ----

function clear() {
  const option = (name, checked, heading, text) =>
    el('label', { className: 'option' }, el('span', {}, heading, el('small', {}, text)), el('input', { type: 'checkbox', name, checked }), el('i'));
  const button = el('button', { className: 'button primary', type: 'submit' }, 'Clear');
  const form = el('form', { className: 'clear' },
    option('history', true, 'Browsing history', 'Bookmarks stay'),
    option('cache', true, 'Cached files', 'Sites may load slower the first time'),
    option('cookies', false, 'Cookies', 'Signs you out of most websites'),
    button);
  form.onsubmit = (e) => {
    e.preventDefault();
    const pick = (name) => form.elements[name].checked;
    button.disabled = true;
    send('clearData', { history: pick('history'), cookies: pick('cookies'), cache: pick('cache') });
  };
  form.onchange = () => { button.disabled = !form.querySelector(':checked'); };
  return [form];
}

export function showCleared() {
  const button = body.querySelector('.clear .primary');
  if (!button) return;
  button.textContent = 'Cleared';
  setTimeout(() => {
    button.textContent = 'Clear';
    button.disabled = false;
  }, 2000);
}

// ---- Settings ----

function mark(row, on) {
  row.setAttribute('aria-pressed', on);
  row.lastChild.replaceChildren(...(on ? [icon('check')] : []));
}

function settings() {
  const engines = el('div', {}, ...state.engines.map((e) => {
    const row = el('button', { className: 'row', onclick: () => send('engine', { id: e.id }) },
      el('img', { src: `/engines/${e.id}`, alt: '' }), el('span', { className: 'title' }, e.name), el('small'));
    row.dataset.engine = e.id;
    mark(row, e.id === state.engine.id);
    return row;
  }));
  const themes = el('div', { className: 'segmented' }, ...[['system', 'Automatic'], ['light', 'Light'], ['dark', 'Dark']].map(([value, name]) => {
    const b = el('button', { onclick: () => send('theme', { value }) }, name);
    b.dataset.themeChoice = value;
    b.setAttribute('aria-pressed', value === state.theme);
    return b;
  }));
  return [
    el('h2', {}, 'Search engine'), engines,
    el('h2', {}, 'Appearance'), themes,
    el('h2', {}, 'Privacy'), el('div', {}, el('button', { className: 'button', onclick: () => send('sheet', { name: 'clear' }) }, 'Clear data')),
  ];
}

const VIEWS = { history: list, bookmarks: list, clear, settings };
