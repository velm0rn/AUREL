// Icons: Lucide (ISC licence), https://lucide.dev
const ICONS = {
  back: 'm12 19-7-7 7-7M19 12H5',
  forward: 'M5 12h14M12 5l7 7-7 7',
  reload: 'M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8M21 3v5h-5',
  close: 'M18 6 6 18M6 6l12 12',
  plus: 'M5 12h14M12 5v14',
  check: 'M20 6 9 17l-5-5',
  menu: 'M4 12h16M4 6h16M4 18h16',
  panel: 'M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM9 3v18',
  search: 'm21 21-4.3-4.3M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0z',
  page: 'M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7zM14 2v4a2 2 0 0 0 2 2h4',
  star: 'M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z',
  clock: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0zM12 6v6l4 2',
  settings: 'M20 7h-9M14 17H5M20 17a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM10 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0z',
  trash: 'M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2',
  print: 'M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2M6 9V3h12v6M6 14h12v8H6z',
  code: 'm16 18 6-6-6-6M8 6l-6 6 6 6',
  undo: 'M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11',
  lock: 'M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM7 11V7a5 5 0 0 1 10 0v4',
  warning: 'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3M12 9v4M12 17h.01',
};

export function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', `i i-${name}`);
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(svg.namespaceURI, 'path');
  path.setAttribute('d', ICONS[name]);
  svg.append(path);
  return svg;
}

export function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

export const send = (cmd, args = {}) =>
  fetch('/cmd', { method: 'POST', body: JSON.stringify({ cmd, ...args }) });

export const host = (url) => url.replace(/^\w+:\/\/(www\.)?/, '').split('/')[0];
export const label = (page) => page.title || host(page.url) || page.url;

// ---- Motion ----

export const calm = matchMedia('(prefers-reduced-motion: reduce)');
const ease = () => getComputedStyle(document.documentElement).getPropertyValue('--ease').trim();

/** Animates with the one curve from tokens.css. Does nothing when Windows has animations turned off. */
export function move(node, frames, duration = 320, options = {}) {
  if (calm.matches) return { finished: Promise.resolve() };
  return node.animate(frames, { duration, easing: ease(), ...options });
}

/** Content arriving: a short fade and rise, one after another. */
export function rise(nodes) {
  [...nodes].slice(0, 6).forEach((node, i) => move(node,
    [{ opacity: 0, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none' }], 400, { delay: i * 40, fill: 'backwards' }));
}

/** Lets `change` rearrange `nodes`, then slides each one from its old place to its new one. */
export function flip(nodes, change) {
  const before = new Map([...nodes].map((n) => [n, n.getBoundingClientRect().top]));
  change();
  for (const [node, top] of before) {
    if (!node.isConnected) continue;
    const by = top - node.getBoundingClientRect().top;
    if (Math.abs(by) > 1) move(node, [{ transform: `translateY(${by}px)` }, { transform: 'none' }]);
  }
}

addEventListener('contextmenu', (e) => e.preventDefault());
// Dropping a file or link on the UI must not navigate it away.
addEventListener('dragover', (e) => e.preventDefault());
addEventListener('drop', (e) => e.preventDefault());
