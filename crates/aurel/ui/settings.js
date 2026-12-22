// The Settings page. Looks apply as you change them; everything else is confirmed by Rust.
import { el, icon, rise, send } from '/shared.js';
import { ACCENTS, DEFAULTS, GRADIENTS } from '/look.js';
import { editBackground, pickImage, sendAvatar } from '/background.js';

const SECTIONS = [
  ['appearance', 'Appearance', 'palette'], ['newtab', 'New tab page', 'image'], ['search', 'Search', 'search'],
  ['users', 'Users', 'users'], ['passwords', 'Passwords and autofill', 'key-round'], ['extensions', 'Extensions', 'puzzle'],
  ['downloads', 'Downloads', 'download'], ['privacy', 'Privacy', 'shield'],
];
const AVATARS = ['user', 'cat', 'dog', 'bird', 'fish', 'rabbit', 'ghost', 'rocket', 'leaf', 'flower-2', 'moon', 'coffee', 'gamepad-2'];

let section = 'appearance';
let state = {};
let chromium = { prefs: [], ask: false, folder: '' };
let look = DEFAULTS;
let setLook = () => {};
let editing = null; // the user being edited, 'new', or null
let removing = null; // the user whose removal needs confirming
let drawn = '';
let page = null;

// ---- Building blocks ----

const heading = (text) => el('h2', {}, text);
const button = (text, onclick, name = '') => el('button', { type: 'button', className: `button ${name}`, onclick }, text);
const note = (text) => el('p', { className: 'note' }, text);

function toggle(text, hint, checked, onchange) {
  return el('label', { className: 'option' }, el('span', {}, text, el('small', {}, hint)),
    el('input', { type: 'checkbox', checked, onchange() { onchange(this.checked); } }), el('i'));
}

function choice(label, options, value, onchange) {
  const group = el('div', { className: 'segmented', role: 'group' }, ...options.map(([id, name]) => {
    const b = el('button', { type: 'button', onclick: () => onchange(id) }, name);
    b.setAttribute('aria-pressed', id === value);
    return b;
  }));
  group.setAttribute('aria-label', label);
  return group;
}

export function slider(text, value, min, max, unit, onchange) {
  const shown = el('output', {}, `${value}${unit}`);
  const fill = (v) => input.style.setProperty('--fill', `${((v - min) / (max - min)) * 100}%`);
  const input = el('input', { type: 'range', min, max, value, oninput() {
    fill(this.value);
    shown.textContent = `${this.value}${unit}`;
    onchange(Number(this.value));
  } });
  fill(value);
  input.setAttribute('aria-label', text);
  return el('label', { className: 'slider' }, el('span', {}, text), input, shown);
}

/** Round colour buttons, followed by a free choice. */
function colors(label, list, value, onchange, extra) {
  const group = el('div', { className: 'swatches', role: 'group' }, ...(extra ? [extra] : []), ...list.map((c) => {
    const b = el('button', { type: 'button', className: 'swatch', title: c, onclick: () => onchange(c) });
    b.style.background = c;
    b.setAttribute('aria-label', c);
    b.setAttribute('aria-pressed', c.toLowerCase() === value.toLowerCase());
    return b;
  }), hexField(`${label}, any colour`, value || '#0A66CC', onchange));
  group.setAttribute('aria-label', label);
  return group;
}

function hexField(label, value, onchange) {
  const dot = el('i');
  dot.style.background = value;
  const input = el('input', { type: 'text', value, maxLength: 7, spellcheck: false, oninput() {
    const ok = /^#[0-9a-f]{6}$/i.test(this.value);
    if (ok) { dot.style.background = this.value; onchange(this.value); }
  } });
  input.setAttribute('aria-label', label);
  return el('span', { className: 'field hex' }, dot, input);
}

export function avatar(user, size = 24, version = state.pictures ?? 0) {
  const node = el('b', { className: 'avatar' });
  node.style.cssText = `width:${size}px;height:${size}px;background:${user.color}`;
  node.append(user.photo ? el('img', { src: `/avatar/${user.id}?${version}`, alt: '' }) : icon(user.icon));
  return node;
}

// ---- Sections ----

const pref = (name) => chromium.prefs.find((p) => p[0] === name);
const prefToggle = (name, text, hint) => (pref(name) ? [toggle(text, hint, pref(name)[1], (on) => send('pref', { name, on }))] : []);

const VIEWS = {
  appearance: () => [
    heading('Theme'), choice('Theme', [['system', 'Automatic'], ['light', 'Light'], ['dark', 'Dark']], state.theme, (value) => send('theme', { value })),
    heading('Tabs'), choice('Tabs', [['vertical', 'Side panel'], ['horizontal', 'Across the top']], look.tabs, (tabs) => setLook({ tabs })),
    heading('Accent colour'), colors('Accent colour', ACCENTS, look.accent || ACCENTS[0], (accent) => setLook({ accent })),
    heading('Background'), ...background(),
    heading('Frosting'),
    slider('Panel opacity', look.panel, 0, 100, '%', (panel) => setLook({ panel })),
    slider('Blur', look.blur, 0, 80, ' px', (blur) => setLook({ blur })),
    heading('Shape'),
    slider('Roundness', look.round, 0, 200, '%', (round) => setLook({ round })),
    toggle('Gap around pages', 'Shows the background at the edges of web pages', look.gap, (gap) => setLook({ gap })),
    el('div', { className: 'buttons' }, button('Reset appearance', () => setLook({ ...DEFAULTS }))),
  ],

  newtab: () => [
    heading('Show'),
    toggle('Logo', '', look.logo, (logo) => setLook({ logo })),
    toggle('Search bar', '', look.search, (search) => setLook({ search })),
    toggle('Shortcuts', 'History, downloads and private tabs', look.shortcuts, (shortcuts) => setLook({ shortcuts })),
    toggle('Clock', '', look.clock, (clock) => setLook({ clock })),
    heading('Logo'), slider('Size', look.logoSize, 32, 160, ' px', (logoSize) => setLook({ logoSize })),
    heading('Background'), ...background(),
  ],

  search: () => [heading('Search engine'), el('div', {}, ...state.engines.map((e) => {
    const on = e.id === state.engine.id;
    const row = el('button', { type: 'button', className: 'row', onclick: () => send('engine', { id: e.id }) },
      el('img', { src: `/engines/${e.id}`, alt: '' }), el('span', { className: 'title' }, e.name), el('small', {}, ...(on ? [icon('check')] : [])));
    row.setAttribute('aria-pressed', on);
    return row;
  }))],

  users: () => [
    note('Each user has their own tabs, bookmarks, history, passwords, extensions and appearance. Anyone at this PC can switch, so this does not keep data secret.'),
    el('div', { className: 'people' }, ...state.users.map(person)),
    editing === 'new' ? personForm({ name: '', icon: 'cat', color: ACCENTS[1] }) : el('div', { className: 'buttons' }, button('Add user', () => { editing = 'new'; render(); }, 'primary')),
  ],

  passwords: () => [
    heading('Passwords'),
    el('div', { className: 'buttons' }, button('Saved passwords', () => send('openPage', { page: 'passwords' }), 'primary')),
    ...prefToggle('savePasswords', 'Offer to save passwords', 'Stored on this PC, encrypted for your Windows account'),
    ...prefToggle('autoSignIn', 'Sign in automatically', 'Uses saved passwords without asking'),
    heading('Autofill'),
    ...prefToggle('saveAddresses', 'Addresses', 'Save and fill names, addresses and phone numbers'),
    ...prefToggle('saveCards', 'Payment cards', 'Save and fill cards'),
    el('div', { className: 'buttons' }, button('Saved addresses', () => send('openPage', { page: 'addresses' })), button('Saved cards', () => send('openPage', { page: 'cards' }))),
  ],

  extensions: () => [
    note('Extensions come from the Chrome Web Store. They do not run in private tabs, and some that act on a click without opening a window only work partly.'),
    el('div', { className: 'buttons' }, button('Get extensions', () => send('openPage', { page: 'store' }), 'primary'), button('Manage extensions', () => send('openPage', { page: 'extensions' }))),
    ...(state.extensions.length ? [heading('Show in the toolbar'), ...state.extensions.map((e) =>
      toggle(e.name, '', !look.hidden.includes(e.id), (on) => setLook({ hidden: on ? look.hidden.filter((id) => id !== e.id) : [...look.hidden, e.id] })))] : []),
    heading('Safety'),
    ...prefToggle('blockOutsideExtensions', 'Block extensions from other programs', 'Programs on this PC cannot add extensions without asking'),
  ],

  downloads: () => [
    toggle('Ask where to save each file', `Otherwise files go to ${chromium.folder || 'your Downloads folder'}`, chromium.ask, (on) => send('askWhereToSave', { on })),
    el('div', { className: 'buttons' }, button('Show downloads', () => send('sheet', { name: 'downloads' }))),
  ],

  privacy: () => [
    ...prefToggle('httpsOnly', 'Always use secure connections', 'Warns before opening a site that is not encrypted'),
    el('div', { className: 'buttons' }, button('Clear data', () => send('sheet', { name: 'clear' })), button('New private tab', () => send('newPrivateTab'))),
  ],
};

function background() {
  const picture = look.background === 'image';
  const choose = () => pickImage((file) => editBackground(page.querySelector('.section'), file, look, (patch) => { setLook(patch); render(); }, render));
  const presets = el('div', { className: 'gradients', role: 'group' }, ...GRADIENTS.map(([name, from, to]) => {
    const b = el('button', { type: 'button', title: name, onclick: () => setLook({ background: 'gradient', from, to }) });
    b.style.background = `linear-gradient(${from}, ${to})`;
    b.setAttribute('aria-label', name);
    b.setAttribute('aria-pressed', !picture && look.from === from && look.to === to);
    return b;
  }));
  presets.setAttribute('aria-label', 'Gradient');
  const custom = (key, name) => hexField(name, look[key], (value) => setLook({ background: 'gradient', [key]: value }, true));
  return [
    presets,
    el('div', { className: 'pair' }, el('span', {}, 'Top'), custom('from', 'Top colour'), el('span', {}, 'Bottom'), custom('to', 'Bottom colour')),
    el('div', { className: 'buttons' }, button(picture ? 'Change picture' : 'Use a picture', choose),
      ...(picture ? [button('Remove picture', () => setLook({ background: 'gradient' }))] : [])),
    ...(picture ? [slider('Fade picture', look.fade, 0, 90, '%', (fade) => setLook({ fade }))] : []),
  ];
}

function person(user) {
  if (editing === user.id) return personForm(user);
  const current = user.id === state.user;
  const row = el('div', { className: 'person' }, avatar(user, 32), el('span', { className: 'title' }, user.name, el('small', {}, current ? 'Using AUREL now' : '')));
  if (removing === user.id) {
    row.append(el('small', {}, 'Delete all their data?'), button('Keep', () => { removing = null; render(); }),
      button('Delete', () => { removing = null; send('removeUser', { id: user.id }); }, 'danger'));
    return row;
  }
  if (!current) row.append(button('Switch', () => send('switchUser', { id: user.id })));
  row.append(button('Edit', () => { editing = user.id; render(); }));
  if (!current && user.id !== 'Default') row.append(button('Delete', () => { removing = user.id; render(); }));
  return row;
}

function personForm(user) {
  const draft = { ...user };
  const isNew = !user.id;
  const preview = el('div');
  const show = () => preview.replaceChildren(avatar(draft, 56));
  const name = el('input', { type: 'text', value: draft.name, placeholder: 'Name', maxLength: 40, spellcheck: false });
  name.setAttribute('aria-label', 'Name');
  const press = (group, b) => group.querySelectorAll('button').forEach((x) => x.setAttribute('aria-pressed', x === b));
  const icons = el('div', { className: 'avatars', role: 'group' }, ...AVATARS.map((id) => {
    const b = el('button', { type: 'button', onclick() { Object.assign(draft, { icon: id, photo: false }); press(icons, b); show(); } }, icon(id));
    b.setAttribute('aria-label', id.replace(/-.*/, ''));
    b.setAttribute('aria-pressed', id === draft.icon && !draft.photo);
    return b;
  }));
  icons.setAttribute('aria-label', 'Avatar');
  const tint = colors('Avatar colour', ACCENTS, draft.color, (c) => {
    draft.color = c;
    press(tint, [...tint.querySelectorAll('.swatch')].find((b) => b.title === c));
    show();
  });
  const done = () => { editing = null; render(); };
  const form = el('form', { className: 'person-form' },
    el('div', { className: 'identity' }, preview, el('span', { className: 'field' }, name)), icons, tint,
    el('div', { className: 'buttons' }, el('button', { className: 'button primary' }, isNew ? 'Add user' : 'Save'), button('Cancel', done),
      ...(isNew ? [] : [button('Use a photo', () => pickImage(async (file) => { await sendAvatar(file, user.id); done(); }))])));
  form.onsubmit = (e) => {
    e.preventDefault();
    if (!name.value.trim()) return name.focus();
    const { icon: picture, color, photo } = draft;
    if (isNew) send('addUser', { name: name.value, icon: picture, color });
    else send('editUser', { id: user.id, name: name.value, icon: picture, color, photo: !!photo });
    done();
  };
  show();
  if (isNew) setTimeout(() => name.focus());
  return form;
}

// ---- The page ----

function render() {
  if (!page?.isConnected) return;
  const view = el('div', { className: 'section' }, el('h1', {}, SECTIONS.find((s) => s[0] === section)[1]), ...VIEWS[section]());
  page.querySelector('.section').replaceWith(view);
  for (const b of page.querySelectorAll('nav button')) b.setAttribute('aria-current', b.dataset.section === section ? 'page' : 'false');
}

export function openSettings(name, now, currentLook, change) {
  section = name;
  editing = removing = null;
  [state, look] = [now, currentLook];
  // `quiet` keeps the page as it is while someone types or drags.
  setLook = (patch, quiet) => {
    look = change(patch);
    if (!quiet && !page.contains(document.activeElement?.closest?.('.slider, .hex'))) render();
  };
  const nav = el('nav', {}, ...SECTIONS.map(([id, text, picture]) => {
    const b = el('button', { type: 'button', onclick: () => { section = id; editing = removing = null; render(); rise([page.querySelector('.section')]); } }, icon(picture), el('span', {}, text));
    b.dataset.section = id;
    return b;
  }));
  nav.setAttribute('aria-label', 'Settings');
  page = el('div', { className: 'settings' }, nav, el('div', { className: 'section' }));
  setTimeout(render);
  return [page];
}

/** Redraws only when something this page shows has changed. */
export function updateSettings(now, currentLook, settings) {
  [state, look] = [now, currentLook];
  if (settings) chromium = settings;
  const key = JSON.stringify([state.users, state.user, state.engine?.id, state.theme, state.pictures, state.extensions, chromium]);
  if (key === drawn) return;
  drawn = key;
  if (!page?.querySelector('.editor')) render();
}
