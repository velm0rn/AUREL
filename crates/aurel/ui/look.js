// How AUREL looks, as chosen in Settings. Colours are adjusted just enough to keep text readable.
// Tested by tools/test_look.mjs.

export const DEFAULTS = {
  tabs: 'vertical', // or 'horizontal'
  accent: '', // empty: the theme's blue
  background: 'gradient', // or 'image'
  from: '#FFFFFF',
  to: '#CBC5F1',
  fade: 20, // how much white or black covers the picture, %
  range: [0, 1], // darkest and lightest part of the picture
  narrow: false, // side panel shows icons only
  panel: 45, // opacity of the tabs panel, buttons and fields, %
  blur: 30,
  round: 100, // corner radius, % of the design's
  gap: false, // space around web pages
  logo: true,
  logoSize: 56,
  search: true,
  shortcuts: true,
  clock: false,
  hidden: [], // ids of extensions without a toolbar button
};

export const GRADIENTS = [
  ['Lavender', '#FFFFFF', '#CBC5F1'], ['Sky', '#FFFFFF', '#B9DCF7'], ['Mint', '#FFFFFF', '#BCE5D2'],
  ['Peach', '#FFFFFF', '#F8CFBC'], ['Rose', '#FFFFFF', '#F5C3D6'], ['Sand', '#FFFDF8', '#E6D8BF'],
  ['Dusk', '#FBE3D3', '#BAC2EB'], ['Stone', '#F6F6F7', '#CDCED4'],
];
export const ACCENTS = ['#0A66CC', '#6B4FD8', '#C2377E', '#C8372D', '#B4540A', '#1F7A4D', '#0E7490', '#4A4A50'];

const INK = { light: ['#1D1D1F', '#45454B'], dark: ['#F5F5F7', '#BEBEC3'] };
const HOVER = { light: 0.08, dark: 0.11 }; // --control-hover in tokens.css

const parse = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const hex = (rgb) => '#' + rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
export const mix = (a, b, t) => hex(parse(a).map((v, i) => v + (parse(b)[i] - v) * t));
function luminance(color) {
  const [r, g, b] = parse(color).map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** Moves `color` towards `target` until `ok` accepts it. */
function adjust(color, target, ok) {
  for (let t = 0; t < 1; t += 0.04) if (ok(mix(color, target, t))) return mix(color, target, t);
  return target;
}

/** Whether `ink` can be read on `color`, also under a hovered control. */
export const readable = (color, ink, dark) =>
  contrast(color, ink) >= 4.5 && contrast(mix(color, dark ? '#FFFFFF' : '#000000', HOVER[dark ? 'dark' : 'light']), ink) >= 4.5;

/** The two window colours for a theme. Dark uses a deep version of the same hues. */
export function gradient({ from, to }, dark) {
  const ink = INK[dark ? 'dark' : 'light'][1];
  const base = dark ? [mix('#141417', from, 0.02), mix('#16151B', to, 0.42)] : [from, to];
  return base.map((c) => adjust(c, dark ? '#000000' : '#FFFFFF', (x) => readable(x, ink, dark)));
}

/** The least panel opacity (%) at which text is readable over a picture whose greys span `range`. */
export function leastOpacity(range, fade, dark) {
  const ink = INK[dark ? 'dark' : 'light'][1];
  const cover = dark ? '#2E2D37' : '#FFFFFF';
  const shades = range.map((v) => mix(hex([v * 255, v * 255, v * 255]), dark ? '#000000' : '#FFFFFF', fade / 100));
  for (let p = 0; p < 100; p += 2) if (shades.every((s) => readable(mix(s, cover, p / 100), ink, dark))) return p;
  return 100;
}

export function accents(color, dark) {
  const page = dark ? '#1C1C1E' : '#FFFFFF';
  return {
    fill: adjust(color, '#000000', (c) => contrast(c, '#FFFFFF') >= 4.5),
    text: adjust(color, dark ? '#FFFFFF' : '#000000', (c) => contrast(c, page) >= 6),
    ring: adjust(color, dark ? '#FFFFFF' : '#000000', (c) => contrast(c, page) >= 3),
  };
}

const HEX = /^#[0-9a-f]{6}$/i;
/** Fills gaps and drops anything that is not valid, so a damaged setting cannot break the window. */
export function clean(look = {}) {
  const out = { ...DEFAULTS };
  for (const [key, normal] of Object.entries(DEFAULTS)) {
    const v = look[key];
    if (typeof v !== typeof normal) continue;
    if (['from', 'to'].includes(key) && !HEX.test(v)) continue;
    if (key === 'accent' && v && !HEX.test(v)) continue;
    if (typeof v === 'number' && !(v >= 0 && v <= 200)) continue;
    if (key === 'hidden' && !(Array.isArray(v) && v.length < 60 && v.every((x) => /^[a-p]{32}$/.test(x)))) continue;
    if (key === 'range' && !(Array.isArray(v) && v.length === 2 && v.every((x) => x >= 0 && x <= 1))) continue;
    out[key] = v;
  }
  if (!['vertical', 'horizontal'].includes(out.tabs)) out.tabs = DEFAULTS.tabs;
  if (!['gradient', 'image'].includes(out.background)) out.background = DEFAULTS.background;
  return out;
}

export function apply(look, { dark, pictures = 0 }) {
  const root = document.documentElement;
  const set = (name, value) => (value === '' ? root.style.removeProperty(name) : root.style.setProperty(name, value));
  const image = look.background === 'image';
  const veil = image ? Math.max(look.panel, leastOpacity(look.range, look.fade, dark)) : look.panel;
  const [from, to] = gradient(look, dark);
  const tint = dark ? '0 0 0' : '255 255 255';
  // F0 lets a little of the Windows blur through.
  set('--background', image
    ? `linear-gradient(rgb(${tint} / ${look.fade}%), rgb(${tint} / ${look.fade}%)), url("/background?${pictures}") center / cover`
    : `linear-gradient(${from}F0, ${to}F0)`);
  set('--veil', `${veil}%`);
  set('--blur', `${look.blur}px`);
  set('--round', look.round / 100);
  set('--logo-size', `${look.logoSize}px`);
  const a = look.accent && accents(look.accent, dark);
  set('--accent', a ? a.ring : '');
  set('--accent-fill', a ? a.fill : '');
  set('--accent-text', a ? a.text : '');
  root.classList.toggle('picture', image);
}
