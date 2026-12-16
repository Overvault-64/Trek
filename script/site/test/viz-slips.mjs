// A good `trek-viz` block of every type, and every slip that can be made in one: what the tests
// read (viz.test.mjs) and draw (viz-draw.test.mjs).

export const common = (kind, body) => `{"version":1,"title":"Demo","summary":"Useful summary","type":"${kind}",${body}}`;

export const GOOD = {
  bar: '"bars":[{"label":"Lake","value":12.5,"tone":"accent"},{"label":"Pass","value":-3}],"x_label":"Place","y_label":"Height","unit":"m"',
  line: '"x_labels":["Mon","Tue","Wed"],"series":[{"label":"Walk","values":[1,2,3],"tone":"info"},{"label":"Ride","values":[4,5.5,6]}],"area":true,"y_label":"Distance","unit":"km"',
  donut: '"parts":[{"label":"Path","value":62},{"label":"Road","value":38,"tone":"warning"}],"unit":"%"',
  stats: '"tiles":[{"label":"Climb","value":"1,284 m","delta":"+12%","trend":[1,2,3],"tone":"positive"},{"label":"Huts","value":"4"}]',
  table: '"columns":["Day","Distance"],"rows":[["Mon",12.5],{"cells":["Tue",8],"tone":"warning"}]',
  heatmap: '"x_labels":["Mon","Tue"],"y_labels":["Lake","Pass"],"values":[[1,2],[3,4]]',
  treemap: '"items":[{"label":"Lake","weight":12},{"label":"Pass","weight":8,"tone":"accent"}]',
  timeline: '"ticks":["May","Jun","Jul"],"events":[{"label":"Survey","start":"May","end":"Jun","lane":"Crew","tone":"info"},{"label":"Open","start":"Jul"}]',
  flow: '"nodes":[{"id":"a","label":"Car park","detail":"free","group":"Valley"},{"id":"b","label":"Hut","tone":"accent"}],"edges":[{"from":"a","to":"b","label":"path"}]',
  layers: '"layers":[{"label":"Summit","detail":"rock","items":["Cairn","Cross"],"tone":"accent"},{"label":"Wood"}]',
  mockup: '"nodes":[{"kind":"frame","device":"phone","text":"Trail","children":[{"kind":"tabs","value":"Map","children":[{"kind":"text","text":"Map"},{"kind":"text","text":"List"}]},{"kind":"toggle","text":"Offline","value":"on"},{"kind":"progress","text":"Climbed","value":"64%"}]}]',
};

/** One good block's every slip: each character deleted, doubled, swapped and cut at, and each
 * value removed, emptied, retyped, repeated and oversized. */
export function* slips(block) {
  for (let i = 0; i <= block.length; i++) {
    yield block.slice(0, i);
    yield block.slice(i);
    if (i === block.length) break;
    yield block.slice(0, i) + block.slice(i + 1);
    yield block.slice(0, i) + block[i] + block.slice(i);
    for (const c of '"\'{}[],:0- \n\\') yield block.slice(0, i) + c + block.slice(i + 1);
  }
  const at = [];
  const walk = (node, path) => {
    if (path.length) at.push(path);
    if (node && typeof node === 'object') for (const key of Object.keys(node)) walk(node[key], [...path, key]);
  };
  const root = JSON.parse(block);
  walk(root, []);
  const list = Array.from({ length: 300 }, (_, i) => i);
  for (const path of at) {
    const change = (f) => {
      const copy = structuredClone(root);
      const key = path.at(-1);
      const parent = path.slice(0, -1).reduce((o, k) => o[k], copy);
      f(parent, key);
      return JSON.stringify(copy);
    };
    yield change((o, k) => (Array.isArray(o) ? o.splice(k, 1) : delete o[k]));
    yield change((o, k) => Array.isArray(o) && o.push(o[k]));
    yield change((o, k) => Array.isArray(o) && o.push(...list.map(() => o[k])));
    for (const value of [null, '', ' ', 'x'.repeat(9000), '12%', '-5', 'NaN', '$4.2M', 0, -7, 1e300, true, [], [[]], {}, { a: { b: [1, 'c'] } }, list, list.map(String), [null, null]]) {
      yield change((o, k) => (o[k] = value));
    }
  }
}
