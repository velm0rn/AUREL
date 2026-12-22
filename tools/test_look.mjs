// node tools/test_look.mjs: text must stay readable whatever colours or picture people choose.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const source = readFileSync(new URL('../crates/aurel/ui/look.js', import.meta.url), 'utf8');
const { ACCENTS, DEFAULTS, GRADIENTS, accents, clean, contrast, gradient, leastOpacity, mix, readable } =
  await import('data:text/javascript,' + encodeURIComponent(source));

const ink = { false: ['#1D1D1F', '#45454B'], true: ['#F5F5F7', '#BEBEC3'] };
const random = () => '#' + Math.floor(Math.random() * 0x1000000).toString(16).padStart(6, '0');
const pairs = [...GRADIENTS.map((g) => [g[1], g[2]]), ['#000000', '#000000'], ['#FF0000', '#0000FF'], ...Array.from({ length: 300 }, () => [random(), random()])];

for (const dark of [false, true]) {
  for (const [from, to] of pairs) {
    for (const color of gradient({ from, to }, dark)) assert(readable(color, ink[dark][1], dark), `${color} from ${from} ${to}, dark ${dark}`);
  }
  for (const color of [...ACCENTS, '#FFFF00', '#000000', '#FFFFFF', ...pairs.map((p) => p[0])]) {
    const a = accents(color, dark);
    assert(contrast(a.fill, '#FFFFFF') >= 4.5 && contrast(a.text, dark ? '#1C1C1E' : '#FFFFFF') >= 4.5, color);
  }
  for (const range of [[0, 1], [0, 0], [1, 1], [0.3, 0.6]]) {
    for (const fade of [0, 20, 80]) {
      const p = leastOpacity(range, fade, dark);
      for (const v of range) {
        const g = Math.round(v * 255).toString(16).padStart(2, '0');
        const under = mix(`#${g}${g}${g}`, dark ? '#000000' : '#FFFFFF', fade / 100);
        assert(readable(mix(under, dark ? '#2E2D37' : '#FFFFFF', p / 100), ink[dark][1], dark), `${range} ${fade} ${dark}`);
      }
    }
  }
}
// The suggested gradients are used as they are in the light theme.
for (const [name, from, to] of GRADIENTS) assert.deepEqual(gradient({ from, to }, false).map((c) => c.toUpperCase()), [from, to], name);

assert.deepEqual(clean(), DEFAULTS);
assert.deepEqual(clean({ from: 'url(x)', panel: 'x', blur: 9999, tabs: 'diagonal', range: [0, 5], accent: 'red', extra: 1 }), DEFAULTS);
assert.equal(clean({ blur: 10 }).blur, 10);
console.log('look: ok');
