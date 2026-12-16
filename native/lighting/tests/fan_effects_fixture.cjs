// Regenerates fixtures/fan_effects_js.txt from the 3.7 renderer, so the native port is held to it.
// Usage: node fan_effects_fixture.cjs <path to pc_sentinel/frontend/fan_effects.js> > fixtures/fan_effects_js.txt
'use strict';
const {modes, frame} = require(require('path').resolve(process.argv[2]));
const styles = [
  {first: '#00d7cf', last: '#995eff', rate: 8, width: 5, light: 100, reverse: false, origin: 0},
  {first: '#ff3366', last: '#2244ff', rate: 13, width: 2, light: 45, reverse: true, origin: 0.3},
  {first: '#00008b', last: '#ffffff', rate: 3, width: 9, light: 77, reverse: false, origin: 0.75},
];
const lines = [];
for (const mode of modes) {
  styles.forEach((s, k) => {
    const n = [12, 7, 31][k], t = [0, 1.37, 8.9][k];
    const colors = frame(n, t, {...s, mode});
    lines.push([mode, n, t, s.first.slice(1), s.last.slice(1), s.rate, s.width, s.light, s.reverse ? 1 : 0, s.origin, colors.join(',')].join('|'));
  });
}
process.stdout.write(lines.join('\n') + '\n');
