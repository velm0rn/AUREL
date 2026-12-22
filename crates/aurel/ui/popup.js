import { el, host, icon, label, rise, send } from '/shared.js';

const content = document.getElementById('content');

const row = (name, text, hint, cmd, args = {}, disabled = false) =>
  el('button', { className: 'row', disabled, onclick: () => send(cmd, args) },
    icon(name), el('span', { className: 'title' }, text), el('small', {}, hint));

const suggest = ({ items }) => items.map((p) =>
  el('button', { className: 'row', title: p.url, onclick: () => send('navigate', { input: p.url }) },
    icon('clock'), el('span', { className: 'title' }, label(p)), el('small', { className: 'title' }, host(p.url))));

const engine = ({ engines, engine }) => engines.map((e) => {
  const b = el('button', { className: 'row', onclick: () => send('engine', { id: e.id }) },
    el('img', { src: `/engines/${e.id}`, alt: '' }), el('span', { className: 'title' }, e.name), el('small'));
  if (e.id === engine) b.lastChild.append(icon('check'));
  b.setAttribute('aria-pressed', e.id === engine);
  return b;
});

const menu = ({ reopen, page }) => [
  row('plus', 'New tab', 'Ctrl+T', 'newTab'),
  row('undo', 'Reopen closed tab', 'Ctrl+Shift+T', 'reopenTab', {}, !reopen),
  el('hr'),
  row('clock', 'History', '', 'sheet', { name: 'history' }),
  row('star', 'Bookmarks', '', 'sheet', { name: 'bookmarks' }),
  row('trash', 'Clear data', '', 'sheet', { name: 'clear' }),
  el('hr'),
  row('print', 'Print', 'Ctrl+P', 'print', {}, !page),
  row('code', 'Developer tools', 'F12', 'devTools', {}, !page),
  row('settings', 'Settings', '', 'sheet', { name: 'settings' }),
];

let shown = null;
window.aurel = (data) => {
  if ('dark' in data) document.documentElement.dataset.theme = data.dark ? 'dark' : 'light';
  if ('select' in data) [...content.children].forEach((r, i) => r.classList.toggle('selected', i === data.select));
  if (data.closed) shown = null;
  if (!data.kind) return;
  content.replaceChildren(...{ suggest, menu, engine }[data.kind](data));
  // Suggestions redraw on every key; only the first set is animated.
  if (shown !== data.kind) rise([content]);
  shown = data.kind;
  scrollTo(0, 0);
  send('popupHeight', { h: content.offsetHeight });
};
