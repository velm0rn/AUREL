import { calm, el, flip, icon, label, move, rise, send } from '/shared.js';
import { openSheet, closeSheet, updateSheet, setLibrary, showCleared } from '/sheets.js';

const $ = (id) => document.getElementById(id);
const tabsEl = $('tabs');
let state = { tabs: [], url: '', engine: {} };
let dragging = null;

for (const b of document.querySelectorAll('[data-icon]')) b.prepend(icon(b.dataset.icon));
for (const b of document.querySelectorAll('[data-cmd]')) b.onclick = () => send(b.dataset.cmd);
for (const b of document.querySelectorAll('[data-sheet]')) b.onclick = () => send('sheet', { name: b.dataset.sheet });

// ---- Tabs ----

const tabEls = new Map();
const present = () => [...tabsEl.querySelectorAll('.tab:not(.leaving)')];

function makeTab(id) {
  const image = el('img', { alt: '', width: 16, height: 16, onerror() { this.hidden = true; } });
  const title = el('span', { className: 'title' });
  const close = el('button', { className: 'icon close', tabIndex: -1, title: 'Close tab' }, icon('close'));
  close.setAttribute('aria-label', 'Close tab');
  const node = el('div', { className: 'tab' }, el('span', { className: 'favicon' }, icon('page'), image), title, close);
  node.setAttribute('role', 'tab');
  close.onclick = (e) => { e.stopPropagation(); send('closeTab', { id }); };
  node.onauxclick = (e) => e.button === 1 && send('closeTab', { id });
  node.onkeydown = (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step) present()[present().indexOf(node) + step]?.focus();
    if (e.key === 'Enter' || e.key === ' ') send('selectTab', { id });
    if (e.key === 'Delete') send('closeTab', { id });
  };
  node.onpointerdown = (e) => {
    if (e.button || e.target.closest('.close')) return;
    send('selectTab', { id });
    node.setPointerCapture(e.pointerId);
    dragging = { id, node, y: e.clientY, top: node.offsetTop, moved: false };
  };
  node.onpointermove = (e) => {
    if (dragging?.node !== node || (!dragging.moved && Math.abs(e.clientY - dragging.y) < 5)) return;
    dragging.moved = true;
    node.classList.add('dragging');
    const others = present().filter((t) => t !== node);
    const start = tabsEl.getBoundingClientRect().top - tabsEl.scrollTop;
    const next = others.find((t) => e.clientY < start + t.offsetTop + t.offsetHeight / 2) ?? null;
    const now = present()[present().indexOf(node) + 1] ?? null;
    if (next !== now) flip(others, () => tabsEl.insertBefore(node, next));
    node.style.transform = `translateY(${e.clientY - dragging.y + dragging.top - node.offsetTop}px)`;
    placePill(node);
  };
  node.onpointerup = node.onpointercancel = () => {
    if (dragging?.node !== node) return;
    const { moved } = dragging;
    dragging = null;
    node.classList.remove('dragging');
    if (moved) {
      move(node, [{ transform: node.style.transform }, { transform: 'none' }]);
      node.style.transform = '';
      placePill(node);
      send('moveTab', { id, to: present().indexOf(node) });
    } else drawTabs();
  };
  return Object.assign(node, { image, titleEl: title });
}

// One highlight slides between tabs.
let pillTop = null;
function placePill(node) {
  const pill = $('pill');
  pill.hidden = !node || !!dragging?.moved;
  if (pill.hidden) { pillTop = null; return; }
  const top = node.offsetTop;
  if (top === pillTop) return;
  pill.style.transform = `translateY(${top}px)`;
  if (pillTop !== null) move(pill, [{ transform: `translateY(${pillTop}px)` }, { transform: `translateY(${top}px)` }]);
  pillTop = top;
}

function drawTabs() {
  if (dragging) return;
  const first = tabEls.size === 0;
  const ids = new Set(state.tabs.map((t) => t.id));
  const entering = [];
  flip(tabEls.values(), () => {
    for (const [id, node] of tabEls) {
      if (ids.has(id)) continue;
      tabEls.delete(id);
      node.style.top = `${node.offsetTop}px`;
      node.classList.add('leaving');
      move(node, [{ opacity: 1 }, { opacity: 0 }], 120).finished.finally(() => node.remove());
    }
    state.tabs.forEach((t, i) => {
      if (!tabEls.has(t.id)) {
        tabEls.set(t.id, makeTab(t.id));
        entering.push(tabEls.get(t.id));
      }
      const node = tabEls.get(t.id);
      const at = present()[i];
      if (at !== node) tabsEl.insertBefore(node, at ?? null);
    });
  });
  if (!first) for (const node of entering) move(node, [{ opacity: 0, transform: 'translateY(-8px)' }, { opacity: 1, transform: 'none' }]);
  for (const t of state.tabs) {
    const node = tabEls.get(t.id);
    const active = t.id === state.active;
    node.titleEl.textContent = node.title = t.url ? label(t) : 'New tab';
    node.classList.toggle('loading', t.loading);
    node.tabIndex = active ? 0 : -1;
    if (node.getAttribute('aria-selected') !== String(active)) {
      node.setAttribute('aria-selected', active);
      if (active) node.scrollIntoView({ block: 'nearest' });
    }
    if (node.image.getAttribute('src') !== t.icon) {
      node.image.hidden = !t.icon;
      node.image.setAttribute('src', t.icon);
    }
  }
  placePill(tabEls.get(state.active));
}

$('new-tab').onclick = () => send('newTab');

// ---- Address bar and search bar ----

const bars = [];
class Bar {
  constructor(form, shown) {
    Object.assign(this, { form, shown, input: form.querySelector('input'), engine: form.querySelector('.engine') });
    this.typed = null; // what the user typed, or null when untouched
    this.items = [];
    this.selected = -1;
    bars.push(this);
    // Not if typing has already begun: selecting then would make the next key erase it.
    this.input.onfocus = () => setTimeout(() => this.typed === null && this.input.select());
    this.input.onblur = () => { if (this.typed !== null) this.reset(); };
    this.input.oninput = () => {
      this.typed = this.input.value;
      this.selected = -1;
      this.popup('suggest', { query: this.typed });
    };
    this.input.onkeydown = (e) => this.key(e);
    this.engine.onclick = () => this.popup('engine', {}, 200);
    form.onsubmit = (e) => {
      e.preventDefault();
      const input = this.input.value;
      if (!input.trim()) return;
      this.typed = null;
      this.items = [];
      this.input.blur();
      send('navigate', { input });
    };
  }
  popup(kind, extra = {}, width) {
    const r = this.form.getBoundingClientRect();
    send('popup', { kind, x: Math.round(r.left), y: Math.round(r.bottom) + 6, w: Math.round(width ?? r.width), ...extra });
  }
  key(e) {
    if (e.key === 'Escape') {
      this.reset();
      this.input.select();
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && this.items.length) {
      e.preventDefault();
      const n = this.items.length + 1; // one extra stop: what was typed
      this.selected = (this.selected + 1 + (e.key === 'ArrowDown' ? 1 : n - 1)) % n - 1;
      this.input.value = this.selected < 0 ? this.typed : this.items[this.selected].url;
      send('popupSelect', { index: this.selected });
    }
  }
  reset() {
    this.typed = null;
    this.items = [];
    this.selected = -1;
    this.draw();
    send('popupClose');
  }
  draw() {
    if (this.typed === null) this.input.value = this.shown();
  }
}
const address = new Bar($('address'), () => state.url);
const search = new Bar($('search'), () => '');

function drawEngine(engine) {
  if (state.engineId === engine.id) return;
  const first = !state.engineId;
  state.engineId = engine.id;
  search.input.placeholder = `Search ${engine.name}`;
  for (const { engine: button } of bars) {
    const old = button.querySelector('img');
    const logo = el('img', { src: `/engines/${engine.id}`, alt: engine.name });
    button.title = `Search engine: ${engine.name}`;
    button.append(logo);
    if (first) continue;
    move(logo, [{ opacity: 0, transform: 'scale(.8)' }, { opacity: 1, transform: 'none' }]);
    if (old) move(old, [{ opacity: 1 }, { opacity: 0 }], 120).finished.finally(() => old.remove());
  }
}

function drawSecurity() {
  const kind = state.url.startsWith('https:') ? ['lock', 'Connection is secure']
    : state.url.startsWith('http:') ? ['warning', 'Connection is not secure'] : ['', ''];
  const node = $('security');
  if (node.dataset.kind === kind[0]) return;
  node.dataset.kind = kind[0];
  node.title = kind[1];
  node.setAttribute('aria-label', kind[1]);
  node.hidden = !kind[0];
  node.replaceChildren(...(kind[0] ? [icon(kind[0])] : []));
}

// ---- Toolbar and sidebar ----

$('back').onclick = () => send('back');
$('forward').onclick = () => send('forward');
$('reload').onclick = () => send(state.loading ? 'stop' : 'reload');
$('settings').onclick = () => send('sheet', { name: 'settings' });
$('bookmark').onclick = () => {
  if ($('bookmark').getAttribute('aria-pressed') === 'false') move($('bookmark').firstChild, [{ transform: 'scale(.7)' }, { transform: 'none' }]);
  send('bookmark');
};
$('menu').onclick = () => {
  if ($('menu').getAttribute('aria-expanded') === 'true') return send('popupClose');
  const r = $('menu').getBoundingClientRect();
  send('popup', { kind: 'menu', x: Math.round(r.right) - 240, y: Math.round(r.bottom) + 6, w: 240 });
};

const collapsed = () => document.body.classList.contains('collapsed');
const layout = () => send('layout', { top: 48, left: collapsed() ? 52 : 220, right: 8, bottom: 8 });
let layoutTimer;
$('toggle').onclick = () => {
  const now = document.body.classList.toggle('collapsed');
  $('toggle').setAttribute('aria-expanded', !now);
  $('toggle').setAttribute('aria-label', now ? 'Expand sidebar' : 'Collapse sidebar');
  // Pages resize once: before the sidebar grows, or after it has shrunk. Resizing on every frame would stutter.
  clearTimeout(layoutTimer);
  if (now && !calm.matches) layoutTimer = setTimeout(layout, 320);
  else layout();
};
layout();

// ---- New tab page ----

const home = $('home');
function showHome(show) {
  if (show !== home.hidden) return;
  home.hidden = !show;
  if (show) rise(home.children);
}

// ---- Theme ----

let pointer = [innerWidth / 2, 0];
addEventListener('pointerdown', (e) => { pointer = [e.clientX, e.clientY]; }, true);

function drawTheme(dark) {
  const theme = dark ? 'dark' : 'light';
  const root = document.documentElement;
  if (root.dataset.theme === theme) return;
  const apply = () => { root.dataset.theme = theme; };
  if (!root.dataset.theme || calm.matches) return apply();
  // The new theme spreads out from where you clicked.
  const [x, y] = pointer;
  const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(apply).ready.then(() => root.animate(
    { clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${radius}px at ${x}px ${y}px)`] },
    { duration: 480, easing: 'cubic-bezier(.4,0,.1,1)', pseudoElement: '::view-transition-new(root)' })).catch(() => {});
}

// ---- Updates from Rust ----

let sheet = null;

function drawContent() {
  // While a first page loads, the new tab page stays until there is something to show.
  showHome(!sheet && (!state.url || (!state.showing && !home.hidden)));
}

const toolbar = document.querySelector('.toolbar');
function drawLoading(loading) {
  if (toolbar.classList.contains('loading') === loading) return;
  toolbar.classList.toggle('loading', loading);
  toolbar.classList.toggle('arrived', !loading);
  if (!loading) setTimeout(() => toolbar.classList.remove('arrived'), 500);
  $('reload').replaceChildren(icon(loading ? 'close' : 'reload'));
  $('reload').setAttribute('aria-label', loading ? 'Stop' : 'Reload');
}

window.aurel = (data) => {
  if (data.suggest) for (const bar of bars) if (bar.typed !== null) bar.items = data.suggest;
  if ('popup' in data) $('menu').setAttribute('aria-expanded', data.popup === true);
  if (data.library) setLibrary(data.library);
  if (data.cleared) showCleared();
  if ('sheet' in data) {
    sheet = data.sheet;
    if (sheet) openSheet(sheet, state);
    else closeSheet();
    drawContent();
  }
  if (data.focusAddress) {
    const bar = home.hidden ? address : search;
    bar.input.focus();
    bar.input.select();
  }
  if (!data.state) return;
  if (data.state.active !== state.active) for (const bar of bars) bar.typed = null;
  state = { engineId: state.engineId, ...data.state };
  drawTheme(state.dark);
  drawEngine(state.engine);
  drawTabs();
  for (const bar of bars) bar.draw();
  drawSecurity();
  drawContent();
  drawLoading(state.loading);
  updateSheet(state);
  $('back').disabled = !state.back;
  $('forward').disabled = !state.forward;
  $('reload').disabled = !state.url;
  $('bookmark').hidden = !state.url;
  $('bookmark').setAttribute('aria-pressed', state.bookmarked);
  $('maximize').textContent = state.maximized ? '\uE923' : '\uE922';
  $('maximize').setAttribute('aria-label', state.maximized ? 'Restore' : 'Maximize');
};
