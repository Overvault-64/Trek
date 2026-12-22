// What a `trek-viz` block draws when the strict reader (viz-spec.js) says no. Something always
// does: `trek_core::visualization`'s `lenient.rs` and `salvage.rs` in JavaScript, held to the
// same answers by `fixtures/viz-broken.json`. The iPhone app runs this very file
// (`VizRead.swift`), so it imports nothing and knows nothing of the DOM.
//
// The ladder, top first: repair what is only presentation, draw the marks that can be drawn, use
// another picture when the asked-for one can't hold the data, list any other JSON as its own
// keys and values, and show what can't be read at all as plain text.
//
// The rule over all of it: a picture never misleads. No value is invented, rounded, moved or
// guessed, a missing number is never drawn as zero, and whatever is left out is said in `notes`,
// the quiet line under the picture.

export const VERSION = 1;
export const MAX_PAYLOAD_BYTES = 32 * 1024;
export const MAX_TEXT_CHARS = 256;
export const MAX_MARKS = 128;
export const MAX_MOCK_DEPTH = 8;
export const MAX_ABS_VALUE = 1_000_000_000_000_000;
/** Short strings set in tight places: stat values and deltas, units, ids, lane names, ticks. */
export const MAX_SHORT_CHARS = 48;
export const MAX_SERIES = 6;
export const MAX_PARTS = 12;
export const MAX_TILES = 24;
export const MAX_TREND_POINTS = 256;
export const MAX_COLUMNS = 20;
export const MAX_ROWS = 100;
export const MAX_TABLE_CELLS = 1000;
export const MAX_EVENTS = 64;
export const MAX_FLOW_NODES = 40;
export const MAX_FLOW_EDGES = 80;
export const MAX_LAYERS = 12;
export const MAX_LAYER_ITEMS = 16;
export const MAX_TABS = 12;
/** A year of days on one line. */
export const MAX_LINE_POINTS = 366;
export const MAX_HEAT_CELLS = 400;
/** A month of days across. */
export const MAX_HEAT_COLUMNS = 31;
export const MAX_LANES = 24;
export const MAX_TICKS = 400;

export const MOCK_CONTAINERS = ['row', 'column', 'card', 'list', 'tabs', 'nav', 'frame'];
export const IMAGE_SHAPES = ['wide', 'square', 'tall'];

const MAX_NOTES = 6;
const MAX_PLAIN_CHARS = 2000;
const MAX_PLAIN_LINES = 40;
/** Most marks, points, rows or events looked at: past it they're only counted. */
const MAX_READ = 2000;
const MAX_READ_COLUMNS = 64;

// ---------------------------------------------------------------------------------------------
// A reader of JSON as models actually write it: one that always ends with whatever can be read.
//
// A value is null, a boolean, a string, an array, a `Num` (with the digits it was written with)
// or an `Obj` of members in the order they were written. One the text stops in the middle of is
// left out (`cut`), never finished.

const MAX_CHARS = 256 * 1024;
const MAX_DEPTH = 32;
/** Strings without an end looked for to the end of the text; past it each ends at its line. */
const MAX_LOOSE = 32;

class Num {
  constructor(value, raw) {
    this.value = value;
    this.raw = raw;
  }
}

class Obj {
  constructor(members) {
    this.members = members;
  }
}

/** Whitespace, controls and the invisible marks that come with pasted text. */
function isSpace(c) {
  if (c === undefined) return false;
  const u = c.charCodeAt(0);
  return (
    u <= 0x20 || (u >= 0x7f && u <= 0xa0) || u === 0x1680 || (u >= 0x2000 && u <= 0x200b) || u === 0x2028 || u === 0x2029 || u === 0x202f || u === 0x205f || u === 0x3000 || u === 0xfeff
  );
}

function trimBy(text, drop) {
  let a = 0;
  let b = text.length;
  while (a < b && drop(text[a])) a++;
  while (b > a && drop(text[b - 1])) b--;
  return text.slice(a, b);
}
const trim = (text) => trimBy(text, isSpace);
function trimEnd(text, drop = isSpace) {
  let b = text.length;
  while (b > 0 && drop(text[b - 1])) b--;
  return text.slice(0, b);
}

const QUOTES = '"\'`“”„‘’';
const isQuote = (c) => c !== undefined && QUOTES.includes(c);

/** Whether `close` can end a string `open` began. */
function closes(open, close) {
  if ('“”„'.includes(open)) return '"“”„'.includes(close);
  if ('‘’'.includes(open)) return "'‘’".includes(close);
  return open === close;
}

const JSON_NUMBER = /^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/;
const WORD = /[\p{Alphabetic}\p{N}]/u;

/** A word without quotes: a literal, a number, or text. */
function bare(token) {
  switch (asciiLower(token)) {
    case 'true':
      return true;
    case 'false':
      return false;
    case 'null':
    case 'none':
    case 'undefined':
    case 'nil':
      return null;
  }
  let number = token.startsWith('+') ? token.slice(1) : token;
  if (/^[0-9_]*_[0-9_]*$/.test(number)) number = number.replace(/_/g, '');
  if (number.startsWith('.')) number = `0${number}`;
  if (number.endsWith('.')) number = number.slice(0, -1);
  return JSON_NUMBER.test(number) ? new Num(Number(number), number) : token;
}

const asciiLower = (text) => text.replace(/[A-Z]/g, (c) => c.toLowerCase());

class Reader {
  constructor(text) {
    this.c = text;
    this.i = 0;
    /** The lists (true) and objects open around the one being read. */
    this.open = [];
    this.loose = 0;
    /** The object's own braces were left out, so the text's end is its end. */
    this.unbraced = false;
    this.cut = false;
    this.deep = false;
    this.repeats = false;
    this.extra = false;
  }

  here() {
    return this.c[this.i];
  }

  /** Past whitespace and comments. */
  gap() {
    const { c } = this;
    for (;;) {
      while (isSpace(c[this.i])) this.i++;
      if (c[this.i] !== '/') return;
      if (c[this.i + 1] === '/') {
        while (this.i < c.length && c[this.i] !== '\n') this.i++;
      } else if (c[this.i + 1] === '*') {
        const end = c.indexOf('*/', this.i + 2);
        this.i = end < 0 ? c.length : end + 2;
      } else return;
    }
  }

  fence() {
    const c = this.here();
    return (c === '`' || c === '~') && this.c[this.i + 1] === c && this.c[this.i + 2] === c;
  }

  words(from, to) {
    return WORD.test(this.c.slice(from, to));
  }

  root() {
    this.gap();
    // A ```json line of its own inside the block.
    while (this.fence()) {
      while (this.i < this.c.length && this.here() !== '\n') this.i++;
      this.gap();
    }
    if (this.i >= this.c.length) return undefined;
    const start = this.i;
    let root;
    if (this.here() === '{' || this.here() === '[') root = this.value();
    else if (this.beginsWithKey(isKnownKey)) {
      // The opening brace is missing.
      this.unbraced = true;
      root = new Obj([]);
      this.members(root.members);
    } else {
      let found = this.c.indexOf('{', start);
      if (found < 0) found = this.c.indexOf('[', start);
      if (found < 0) return undefined;
      this.extra = this.words(start, found);
      this.i = found;
      root = this.value();
    }
    // What follows: closers and fences left over, members after a brace closed too early, or
    // something else altogether.
    for (;;) {
      this.gap();
      const c = this.here();
      if (c === undefined) break;
      if (c === '}' || c === ']') this.i++;
      else if (c === ',') {
        this.i++;
        this.gap();
        if (root instanceof Obj && this.beginsWithKey(() => true)) this.members(root.members);
      } else if (this.fence()) {
        while (this.here() === '`' || this.here() === '~') this.i++;
      } else {
        this.extra ||= this.words(this.i, this.c.length);
        break;
      }
    }
    return root;
  }

  /** A key and its colon come next (a key without quotes must be one `known` says is). */
  beginsWithKey(known) {
    const { i, cut, loose } = this;
    const c = this.here();
    let key;
    if (isQuote(c)) key = this.string(c);
    else if (c !== undefined) {
      key = this.bareKey();
      if (!known(key)) key = undefined;
    }
    this.gap();
    const yes = key !== undefined && this.here() === ':';
    Object.assign(this, { i, cut, loose });
    return yes;
  }

  /** A key without quotes, or with only one of them. */
  bareKey() {
    const start = this.i;
    while (this.i < this.c.length && !':=,{}[]\n'.includes(this.here())) this.i++;
    return trimBy(this.c.slice(start, this.i), (c) => isSpace(c) || isQuote(c));
  }

  /** The text's end is where this object should end. */
  ends() {
    return this.unbraced && this.open.length === 0;
  }

  /** The members of an object, past its closing brace. */
  members(out) {
    for (;;) {
      this.gap();
      const c = this.here();
      if (c === undefined) {
        this.cut ||= !this.ends();
        return;
      }
      if (c === '}') {
        this.i++;
        return;
      }
      // A list around this closes: the brace was left out.
      if (c === ']' && this.enclosed(true)) return;
      if (',;:=]'.includes(c)) {
        this.i++;
        continue;
      }
      if (c === '{' || c === '[') {
        // A value without a key.
        const value = this.value();
        if (value === undefined) return;
        this.push(out, '', value);
        continue;
      }
      const quoted = isQuote(c);
      let key;
      if (quoted) {
        key = this.string(c);
        if (key === undefined) return;
      } else {
        key = this.bareKey();
        if (key === '') {
          this.i++;
          continue;
        }
      }
      this.gap();
      const next = this.here();
      if (next === ':' || next === '=') {
        this.i++;
        if (this.here() === '>') this.i++;
        this.gap();
        const first = this.here();
        if (first === undefined) {
          this.cut ||= !this.ends();
          this.push(out, key, null);
          return;
        }
        if (',}]'.includes(first)) this.push(out, key, null);
        else {
          const value = this.value();
          if (value === undefined) return;
          this.push(out, key, value);
        }
      } else if (quoted && (next === '{' || next === '[' || isQuote(next))) {
        // The colon was left out.
        const value = this.value();
        if (value === undefined) return;
        this.push(out, key, value);
      } else if ((next === undefined || ',}]'.includes(next)) && !quoted && /^[0-9.]*$/.test(key)) {
        // `"value": 1,200`: the rest of the number, not a key.
        const last = out[out.length - 1];
        if (last && (last[1] instanceof Num || typeof last[1] === 'string')) {
          last[1] = `${last[1] instanceof Num ? last[1].raw : last[1]},${key}`;
        } else this.push(out, key, null);
      } else this.push(out, key, null);
    }
  }

  push(out, key, value) {
    this.repeats ||= key !== '' && out.length < 64 && out.some(([k]) => k === key);
    out.push([key, value]);
  }

  /** A list (or an object) is open around the one being read. */
  enclosed(list) {
    return this.open.slice(0, -1).includes(list);
  }

  /** The elements of a list, past its closing bracket. */
  elements() {
    const out = [];
    // A comma here follows nothing: the value before it was left out.
    let expecting = true;
    for (;;) {
      this.gap();
      const c = this.here();
      if (c === undefined) {
        this.cut = true;
        return out;
      }
      if (c === ']') {
        this.i++;
        return out;
      }
      if (c === '}' && this.enclosed(false)) return out;
      if (c === ',') {
        this.i++;
        if (expecting) out.push(null);
        expecting = true;
        continue;
      }
      if (c === '}' || c === ':' || c === ';') {
        this.i++;
        continue;
      }
      // `["label":"a", …]`: the object's opening brace was left out.
      if (isQuote(c) && this.open.length < MAX_DEPTH && this.beginsWithKey(() => true)) {
        this.open.push(false);
        const obj = new Obj([]);
        this.members(obj.members);
        this.open.pop();
        out.push(obj);
      } else {
        const value = this.value();
        if (value === undefined) return out;
        out.push(value);
      }
      expecting = false;
    }
  }

  /** The value that begins here; undefined when the text stops in the middle of it. */
  value() {
    const c = this.here();
    if (c === undefined) return undefined;
    if (c === '{' || c === '[') {
      if (this.open.length >= MAX_DEPTH) {
        this.deep = true;
        this.skip();
        return null;
      }
      this.i++;
      this.open.push(c === '[');
      let node;
      if (c === '[') node = this.elements();
      else {
        node = new Obj([]);
        this.members(node.members);
      }
      this.open.pop();
      return node;
    }
    if (isQuote(c)) return this.string(c);
    const start = this.i;
    for (; this.i < this.c.length; this.i++) {
      const h = this.here();
      const spaced = this.i > start && isSpace(this.c[this.i - 1]);
      if (',{}[]\n'.includes(h) || (spaced && isQuote(h)) || (h === '/' && (this.c[this.i + 1] === '/' || this.c[this.i + 1] === '*'))) break;
    }
    if (this.i === start) return null;
    const node = bare(trimBy(this.c.slice(start, this.i), (ch) => isSpace(ch) || isQuote(ch)));
    if (this.i >= this.c.length && !this.ends() && node !== null && typeof node !== 'boolean') {
      // 12 may have been on its way to 128.
      this.cut = true;
      return undefined;
    }
    return node;
  }

  /** Past a list or object too deep to follow. */
  skip() {
    let depth = 0;
    let quoted = false;
    while (this.i < this.c.length) {
      const c = this.c[this.i++];
      if (c === '\\' && quoted) this.i++;
      else if (c === '"') quoted = !quoted;
      else if (!quoted && (c === '{' || c === '[')) depth++;
      else if (!quoted && (c === '}' || c === ']') && --depth === 0) return;
    }
    this.cut = true;
  }

  /** The string that begins at the quote `open`; undefined when the text stops inside it. A
   * quote ends it only where something can follow, so `"the "best" one"` reads whole. */
  string(open) {
    this.i++;
    const start = this.i;
    let out = '';
    let lineEnd = null;
    while (this.i < this.c.length) {
      const c = this.here();
      if (c === '\\') {
        this.i++;
        out += this.escape();
        continue;
      }
      if (closes(open, c) && this.canClose()) {
        this.i++;
        return out;
      }
      if (c === '\n' && lineEnd === null) {
        lineEnd = [this.i, out.length];
        if (this.loose > MAX_LOOSE) break;
      }
      out += c;
      this.i++;
    }
    // No end: its line's, when there are lines after it.
    if (lineEnd && lineEnd[0] > start) {
      this.loose++;
      [this.i] = lineEnd;
      return trimEnd(out.slice(0, lineEnd[1]), (c) => isSpace(c) || c === ',');
    }
    this.i = this.c.length;
    this.cut = true;
    return undefined;
  }

  /** The quote here ends its string: what follows can follow a string. */
  canClose() {
    let j = this.i + 1;
    while (isSpace(this.c[j])) j++;
    const c = this.c[j];
    if (c === undefined || ',:]}'.includes(c)) return true;
    if (c === '/') return this.c[j + 1] === '/' || this.c[j + 1] === '*';
    // Something new after a space: only the comma was left out.
    return j > this.i + 1 && (isQuote(c) || c === '{' || c === '[');
  }

  escape() {
    if (this.i >= this.c.length) return '';
    const c = String.fromCodePoint(this.c.codePointAt(this.i));
    this.i += c.length;
    switch (c) {
      case '"':
      case '\\':
      case '/':
      case "'":
        return c;
      case 'b':
        return '\b';
      case 'f':
        return '\f';
      case 'n':
        return '\n';
      case 'r':
        return '\r';
      case 't':
        return '\t';
      case 'u': {
        const first = this.hex4();
        if (first === null) return '\\u';
        if (first >= 0xdc00 && first < 0xe000) return '�';
        if (first < 0xd800 || first >= 0xe000) return String.fromCharCode(first);
        const back = this.i;
        if (this.c[back] === '\\' && this.c[back + 1] === 'u') {
          this.i += 2;
          const low = this.hex4();
          if (low !== null && low >= 0xdc00 && low < 0xe000) return String.fromCharCode(first, low);
        }
        this.i = back;
        return '�';
      }
      default:
        return `\\${c}`;
    }
  }

  hex4() {
    const digits = this.c.slice(this.i, this.i + 4);
    if (!/^[0-9a-fA-F]{4}$/.test(digits)) return null;
    this.i += 4;
    return parseInt(digits, 16);
  }
}

/** `payload` as far as it can be read: its root, and what was wrong with it. */
export function lenient(payload) {
  // Without the newline that ends a fence's last line: a number cut off before it isn't whole.
  const r = new Reader(trimEnd(payload.slice(0, MAX_CHARS)));
  let root = r.root();
  // Lines without braces that repeat a key or start with a dash are some other notation, whose
  // lists this would run together.
  if (r.unbraced && (r.repeats || payload.split('\n').some((line) => trim(line).startsWith('- ')))) root = undefined;
  return { root, cut: r.cut || payload.length > MAX_CHARS, extra: r.extra, deep: r.deep, repeats: r.repeats };
}

// ---------------------------------------------------------------------------------------------
// Names models give things

const KNOWN_KEYS =
  'version title summary type bars x_label y_label x_labels y_labels values items nodes series area unit parts tiles columns rows events ticks edges layers data slices segments metrics cards kpis headers links connections tiers phases milestones labels categories x_axis y_axis units description subtitle name heading label value weight tone color colour text kind children device start end lane id detail group cells delta trend from to x y points change sparkline size date time at begin until through track swimlane key body content contents components includes source target bar part tile column row item event tick node edge layer child milestone slice';

const table = (text) => new Map(text.split(/\s+/).filter(Boolean).map((pair) => pair.split(':')));

const TYPES = table(`
  bar:bar line:line donut:donut stats:stats table:table heatmap:heatmap treemap:treemap timeline:timeline flow:flow layers:layers mockup:mockup
  table_chart:table data_table:table column:bar area_chart:line sparkline:line
  bars:bar bar_chart:bar bar_graph:bar column_chart:bar histogram:bar line_chart:line area:line
  doughnut:donut pie:donut pie_chart:donut pie_graph:donut stat:stats statistics:stats metrics:stats kpi:stats kpis:stats
  matrix:heatmap gantt:timeline roadmap:timeline schedule:timeline flowchart:flow diagram:flow graph:flow
  layer:layers stack:layers tiers:layers wireframe:mockup mock:mockup`);

const TONES = table(`
  neutral:neutral gray:neutral grey:neutral muted:neutral secondary:neutral default:neutral
  accent:accent primary:accent purple:accent violet:accent
  positive:positive green:positive success:positive ok:positive good:positive
  warning:warning warn:warning yellow:warning orange:warning amber:warning caution:warning
  negative:negative red:negative danger:negative error:negative fail:negative failure:negative critical:negative
  info:info blue:info information:info`);

const MOCK_KINDS = table(`
  row:row column:column card:card text:text metric:metric button:button badge:badge divider:divider input:input toggle:toggle
  progress:progress avatar:avatar image:image list:list tabs:tabs nav:nav frame:frame
  hstack:row col:column vstack:column stack:column box:column container:column div:column section:column group:column
  panel:card sheet:card modal:card dialog:card popup:card screen:card
  label:text heading:text h1:text h2:text h3:text paragraph:text p:text span:text caption:text
  text_field:input field:input search:input search_bar:input textarea:input checkbox:toggle switch:toggle radio:toggle
  slider:progress spinner:progress loader:progress img:image picture:image photo:image placeholder:image icon:avatar
  tag:badge chip:badge pill:badge link:button cta:button hr:divider separator:divider spacer:divider line:divider
  stat:metric kpi:metric counter:metric header:nav footer:nav toolbar:nav navbar:nav menu:nav menubar:nav sidebar:nav tabbar:nav
  tab:tabs segmented:tabs segmented_control:tabs ul:list ol:list window:frame app:frame`);

const MOCK_DEVICES = table(`
  phone:phone browser:browser window:window tablet:tablet
  ios:phone iphone:phone mobile:phone mac:window desktop:window app:window web:browser site:browser page:browser ipad:tablet`);

/** A key or a name as it's compared: "X Labels", "xLabels" and "x_labels" are one. */
const squash = (text) => asciiLower(trim(text).replace(/[_\- ]/g, ''));

const squashed = (names) => new Map([...names].map(([from, to]) => [squash(from), to]));
const TYPE_NAMES = squashed(TYPES);
const TONE_NAMES = squashed(TONES);
const MOCK_NAMES = squashed(MOCK_KINDS);
const DEVICE_NAMES = squashed(MOCK_DEVICES);
const KNOWN = new Set(KNOWN_KEYS.split(' ').map(squash));
const isKnownKey = (key) => KNOWN.has(squash(key));

const names = (text) => text.split(' ').map(squash);

/** Keys that only say how something should look; Trek decides that, so nothing is missing. */
const STYLE = new Set(
  names(
    'color colour colors colours tone background width height style class class_name font legend show_legend theme palette options config stroke fill radius id key index order align padding margin gap orientation direction version schema $schema variant',
  ),
);

const LABEL = names('label name title x category text key id');
const VALUE = names('value y weight size count amount total percent percentage v');
const TONE = names('tone color colour');
const UNIT = names('unit units');
const POINTS = names('values data points value y');
const HEADING = names('label name title header text key id field');
const DETAIL = names('detail description subtitle summary');
/** Names that only a picture's own object has. */
const COLLECTIONS = names('bars series datasets parts slices tiles columns rows events nodes edges layers labels x_labels values items');

const isStyle = (name) => STYLE.has(name) || name.endsWith('color') || name.endsWith('colour');

// ---------------------------------------------------------------------------------------------
// Values as they were written

const isList = (node) => Array.isArray(node);
const isNested = (node) => Array.isArray(node) || node instanceof Obj;
const isScalar = (node) => !isNested(node);
const isFlag = (node) => typeof node === 'boolean';
const items = (node) => (isList(node) ? node : [node]);

/** `text` as code points, which is what the limits count. */
const points = (text) => (/[\ud800-\udfff]/.test(text) ? [...text] : text);
const length = (text) => points(text).length;
const take = (text, n) => {
  const p = points(text);
  return typeof p === 'string' ? p.slice(0, n) : p.slice(0, n).join('');
};

function same(a, b) {
  if (a === b) return true;
  if (a instanceof Num) return b instanceof Num && a.raw === b.raw;
  if (isList(a)) return isList(b) && a.length === b.length && a.every((x, i) => same(x, b[i]));
  if (a instanceof Obj) return b instanceof Obj && a.members.length === b.members.length && a.members.every(([k, v], i) => k === b.members[i][0] && same(v, b.members[i][1]));
  return false;
}

/** An object's members that aren't null, and which of them something has read. */
class Fields {
  constructor(members) {
    this.members = members.filter(([, value]) => value !== null).map(([key, value]) => ({ name: squash(key), key, value, used: false }));
  }

  /** The member under the first of `wanted` there is. One that says the same again counts as
   * read too; one that says something else is left for `rest`. */
  take(wanted, fits = () => true) {
    for (const name of wanted) {
      const found = this.members.find((m) => !m.used && m.name === name && fits(m.value));
      if (!found) continue;
      found.used = true;
      for (const m of this.members) if (wanted.includes(m.name) && same(m.value, found.value)) m.used = true;
      return found.value;
    }
    return undefined;
  }

  has(wanted) {
    return this.members.some((m) => wanted.includes(m.name));
  }

  /** The members nothing read. */
  rest() {
    return this.members.filter((m) => !m.used);
  }

  copy() {
    const copy = new Fields([]);
    copy.members = this.members.map((m) => ({ ...m }));
    return copy;
  }
}

const CURRENCY = '$€£¥₹₩₦₺₽₫₱';
// Lowercase k and uppercase M/B only: "m" and "b" mean too many other things.
const SCALES = [
  ['thousand', 3],
  ['million', 6],
  ['billion', 9],
  ['trillion', 12],
  ['bn', 9],
  ['k', 3],
  ['K', 3],
  ['M', 6],
  ['B', 9],
];

/** `text` as one number and its unit ("$", "%", "ms"; empty for none), where that is all it
 * says: "1,200", "$4.2M", "12%", "340 ms". Anything looser ("~5", "3 of 5", "1,2") is null. */
function measure(text) {
  let rest = trim(text);
  let negative = false;
  let currency = '';
  // The sign and the currency, either first.
  for (let round = 0; round < 2; round++) {
    if (rest[0] === '-' || rest[0] === '−') {
      if (negative) return null;
      negative = true;
      rest = rest.slice(1);
    } else if (rest[0] === '+') rest = rest.slice(1);
    if (rest && CURRENCY.includes(rest[0])) {
      if (currency) return null;
      [currency] = rest;
      rest = trimBy(rest.slice(1), () => false);
      while (isSpace(rest[0])) rest = rest.slice(1);
    }
  }
  const digits = (s) => /^[0-9]*/.exec(s)[0].length;
  let n = digits(rest);
  let number = rest.slice(0, n);
  rest = rest.slice(n);
  if (rest[0] === ',' && n > 0) {
    if (n > 3) return null;
    while (rest[0] === ',') {
      if (digits(rest.slice(1)) !== 3) return null;
      number += rest.slice(1, 4);
      rest = rest.slice(4);
    }
  }
  if (rest[0] === '.') {
    n = digits(rest.slice(1));
    if (n === 0) return null;
    number += rest.slice(0, n + 1);
    rest = rest.slice(n + 1);
  }
  if (!number) return null;
  let exponent = 0;
  const power = /^[eE]([+-]?)([0-9]+)/.exec(rest);
  if (power) {
    if (power[2].length > 3) return null;
    exponent = (power[1] === '-' ? -1 : 1) * Number(power[2]);
    rest = rest.slice(power[0].length);
  }
  rest = trim(rest);
  for (const [word, by] of SCALES) {
    if (rest.startsWith(word) && !/^[\p{Alphabetic}\p{N}]/u.test(rest.slice(word.length))) {
      exponent += by;
      rest = trim(rest.slice(word.length));
      break;
    }
  }
  if (length(rest) > 12 || /[\p{N}\p{Cc}]/u.test(rest)) return null;
  const value = Number(`${number}e${exponent}`);
  if (!Number.isFinite(value) || value > MAX_ABS_VALUE) return null;
  return { value: negative ? -value : value, unit: currency + rest };
}

const SAME_UNITS = new Map([
  ['percent', '%'],
  ['pct', '%'],
  ['percentage', '%'],
  ['usd', '$'],
  ['us$', '$'],
  ['dollars', '$'],
  ['eur', '€'],
  ['euros', '€'],
  ['gbp', '£'],
  ['pounds', '£'],
]);
const unitName = (unit) => {
  const name = asciiLower(trim(unit));
  return SAME_UNITS.get(name) ?? name;
};
const sameUnit = (a, b) => unitName(a) === unitName(b);

/** The one unit `values` are in (null for none), or undefined: they can't share an axis. */
function units(given, values) {
  let worn = null;
  let plain = false;
  for (const { number } of values) {
    if (!number) continue;
    // Nothing is nothing in any unit.
    if (!number.unit) plain ||= number.value !== 0;
    else if (worn === null) worn = number.unit;
    else if (!sameUnit(worn, number.unit)) return undefined;
  }
  if (given !== null) return worn !== null && !sameUnit(worn, given) ? undefined : given;
  return worn !== null && plain ? undefined : worn;
}

/** "12" and "ms" as they're read: "12 ms", "$12", "12%". */
export function withUnit(text, unit) {
  if (!unit || !text) return text;
  if (unit === '%') return `${text}%`;
  if ('$€£¥'.includes(unit)) return text.startsWith('-') ? `-${unit}${text.slice(1)}` : `${unit}${text}`;
  return `${text} ${unit}`;
}

function quoted(input) {
  const text = trim(input);
  return length(text) > 40 ? `“${trimEnd(take(text, 39), (c) => /\s/.test(c))}…”` : `“${text}”`;
}

function scalar(node) {
  if (node === null || node === undefined || isNested(node)) return null;
  if (isFlag(node)) return String(node);
  return node instanceof Num ? node.raw : trim(node);
}

/** Any value as text: its own words, with nothing but punctuation added. `budget.left` bounds
 * what a deep one costs. */
function words(node, glue, budget) {
  if (budget.left === 0) return '';
  const out = [];
  if (isList(node)) {
    for (const item of node) {
      if (budget.left === 0) break;
      const text = words(item, ', ', budget);
      if (text) out.push(text);
    }
    return out.join(glue);
  }
  if (node instanceof Obj) {
    for (const [key, value] of node.members) {
      if (budget.left === 0) break;
      const text = words(value, ', ', budget);
      if (!text) continue;
      const own = ['label', 'name', 'text', 'title', 'value'];
      out.push(node.members.length === 1 && own.includes(squash(key)) ? text : `${trim(key)}: ${text}`);
    }
    return out.join(', ');
  }
  const text = scalar(node) ?? '';
  budget.left = Math.max(0, budget.left - length(text) - 1);
  return text;
}

const said = (node) => words(node, ' ', { left: 4000 });

/** An object that is one mark rather than a map of them: it names its label or its value. */
function looksLikeMark(obj) {
  const has = (wanted) => obj.members.some(([key]) => wanted.includes(squash(key)));
  return has(['label', 'name', 'title']) || (has(['value', 'weight', 'values', 'cells']) && obj.members.length <= 4);
}

const isMap = (node) => node instanceof Obj && !looksLikeMark(node);
const hasList = (obj, wanted) => obj.members.some(([key, value]) => isList(value) && wanted.includes(squash(key)));

/** The entries of a list, or of a map with their keys. */
const listed = (node, map = isMap(node)) => (map ? node.members.map(([key, value]) => ({ key, value })) : items(node).map((value) => ({ key: null, value })));

const count = (n, what) => (n === 1 ? `1 ${what}` : `${n} ${what}s`);

function makeRow(cells, tone) {
  return tone ? { cells, tone } : { cells };
}

const MONTHS = ['january', 'february', 'march', 'april', 'may', 'june', 'july', 'august', 'september', 'october', 'november', 'december'];
const WEEKDAYS = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

/** Where a date, month (1), weekday (2) or quarter (3) sorts among its kind, as [kind, rank]. */
export function timeRank(input) {
  const text = input.trim();
  if (text.length >= 4 && /^[0-9-]+$/.test(text) && !text.includes('--')) {
    const parts = text.split('-');
    if (parts.length > 3 || parts[0].length !== 4 || parts.slice(1).some((p) => p === '')) return null;
    const [month, day] = [Number(parts[1] ?? 0), Number(parts[2] ?? 0)];
    return month <= 12 && day <= 31 ? [0, Number(parts[0]) * 400 + month * 32 + day] : null;
  }
  const tokens = text
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
  const yearToken = tokens.find((t) => /^[0-9]{4}$/.test(t));
  const year = yearToken ? Number(yearToken) : null;
  const named = (list, t) => (t.length >= 3 ? list.findIndex((name) => name.startsWith(t)) : -1);
  for (const t of tokens) {
    const month = named(MONTHS, t);
    if (month >= 0) return [1, (year ?? 0) * 100 + month];
  }
  if (tokens.length === 1 && named(WEEKDAYS, tokens[0]) >= 0) return [2, named(WEEKDAYS, tokens[0])];
  if (tokens.length && /^q[1-4]$/.test(tokens[0]) && tokens.slice(1).every((t) => /^[0-9]+$/.test(t))) return [3, (year ?? 0) * 10 + Number(tokens[0][1])];
  return null;
}

/** The order labels have of their own: all numbers, dates, months, weekdays or quarters. Null
 * when they have none. */
function orderOf(labels) {
  const ranks = [];
  for (const label of labels) {
    let rank = timeRank(label);
    if (!rank) {
      const number = measure(label);
      if (!number || number.unit) return null;
      rank = [9, number.value];
    }
    ranks.push(rank);
  }
  if (!ranks.length) return null;
  // Months and quarters sort only when all of them name their year, or none does.
  const dated = ([kind, rank]) => (kind === 1 || kind === 3) && rank >= 100;
  if (ranks.some((rank) => rank[0] !== ranks[0][0] || dated(rank) !== dated(ranks[0]))) return null;
  return ranks.map((_, i) => i).sort((a, b) => ranks[a][1] - ranks[b][1]);
}

/** A progress node's `value` ("64", "64%") as a fraction, when it is one. */
export function progressFraction(value) {
  const text = trim(trim(value).replace(/%+$/, ''));
  const n = /^[+-]?([0-9]+\.?[0-9]*|\.[0-9]+)([eE][+-]?[0-9]+)?$/.test(text) ? Number(text) : NaN;
  return n >= 0 && n <= 100 ? n / 100 : null;
}

const plainNumber = (node) => node instanceof Num && Number.isFinite(node.value) && Math.abs(node.value) <= MAX_ABS_VALUE;
const NOTHING = { text: null, number: null };

// ---------------------------------------------------------------------------------------------
// Each type, from whatever there is of it

class Salvage {
  constructor(from = null) {
    this.notes = from ? [...from.notes] : [];
    /** Text cut to fit, with the whole of it. */
    this.whole = from ? [...from.whole] : [];
    /** Keys that were read by nothing, in order. */
    this.unused = from ? [...from.unused] : [];
    /** Drawn as something other than what was asked for, or padded out. */
    this.changed = from ? from.changed : false;
  }

  note(note) {
    if (!this.notes.includes(note)) this.notes.push(note);
  }

  /** `text` fit for one line of at most `max` characters; the whole of a cut one is kept. */
  fit(input, max) {
    const text = trim(input.replace(/\p{Cc}/gu, ' '));
    if (length(text) <= max) return text;
    const cut = `${trimEnd(take(text, max - 1))}…`;
    if (this.whole.length < MAX_TABLE_CELLS) this.whole.push([cut, text]);
    return cut;
  }

  line(node) {
    return this.fit(said(node), MAX_TEXT_CHARS);
  }

  short(node) {
    return this.fit(said(node), MAX_SHORT_CHARS);
  }

  /** `node` as text, null when it's blank. */
  opt(node, max) {
    if (node === undefined) return null;
    return this.fit(said(node), max) || null;
  }

  lineOr(node) {
    return node === undefined ? '' : this.line(node);
  }

  /** A label that may come as an object of its own. */
  heading(node) {
    const own = node instanceof Obj ? new Fields(node.members).take(HEADING) : undefined;
    return this.fit(said(own === undefined ? node : own), MAX_TEXT_CHARS);
  }

  headings(node) {
    return node === undefined
      ? []
      : items(node)
          .slice(0, MAX_READ)
          .map((label) => this.heading(label));
  }

  tone(fields) {
    const name = fields.take(TONE, (node) => typeof node === 'string' && TONE_NAMES.has(squash(node)));
    return name === undefined ? undefined : TONE_NAMES.get(squash(name));
  }

  /** Remember what `fields` said that nothing read. */
  leave(fields) {
    for (const { key: written, value } of fields.rest()) {
      const blank = typeof value === 'string' ? trim(value) === '' : isList(value) ? !value.length : value instanceof Obj ? !value.members.length : isFlag(value);
      const key = trim(written);
      if (blank || this.unused.length >= 64 || isStyle(squash(key)) || this.unused.includes(key)) continue;
      this.unused.push(key);
    }
  }

  /** A value as it was written, to be drawn as a number or listed as text. */
  given(node, unitNode) {
    if (node === undefined) return NOTHING;
    let number = plainNumber(node) ? { value: node.value, unit: '' } : typeof node === 'string' ? measure(node) : null;
    let text = said(node);
    // A unit of the mark's own.
    const unit = scalar(unitNode);
    if (unit) {
      if (number && !number.unit) {
        text = withUnit(text, unit);
        number = { value: number.value, unit };
      } else if (!number || !sameUnit(number.unit, unit)) text = withUnit(text, unit);
    }
    return { text: text || null, number };
  }

  /** Say which of `marks` couldn't be drawn. */
  missing(what, marks) {
    if (!marks.length) return;
    if (marks.length > 1) this.note(`${marks.length} ${what} had no usable value`);
    else if (!marks[0].label) this.note(`1 ${what.slice(0, -1)} had no usable value`);
    else if (marks[0].value.text === null) this.note(`${quoted(marks[0].label)} had no value`);
    else this.note(`${quoted(marks[0].label)} isn’t a number: ${quoted(marks[0].value.text)}`);
  }

  showing(shown, of, what) {
    if (shown < of) this.note(`Showing ${shown} of ${of} ${what}`);
  }

  /** Marks of a label and a value, however they're written: objects, `[label, value]` pairs, a
   * map, or a list of values beside a list of labels. */
  pairs(fields, wanted) {
    const source = fields.take(wanted, isNested);
    if (source === undefined) return null;
    const pairs = [];
    let total;
    const fromMark = (obj, label) => {
      const mark = new Fields(obj.members);
      const name = label ?? this.lineOr(mark.take(LABEL));
      const value = mark.take(VALUE, isScalar);
      const unit = mark.take(UNIT);
      const tone = this.tone(mark);
      this.leave(mark);
      return { label: name, value: this.given(value, unit), tone };
    };
    if (isMap(source)) {
      total = source.members.length;
      for (const [key, value] of source.members.slice(0, MAX_READ)) {
        const label = this.fit(key, MAX_TEXT_CHARS);
        pairs.push(value instanceof Obj ? fromMark(value, label) : { label, value: this.given(value) });
      }
    } else {
      const marks = items(source);
      total = marks.length;
      const flat = marks.every(isScalar);
      const beside = flat ? fields.take(names('x_labels labels categories names x'), isList) : undefined;
      if (flat && beside === undefined) return null;
      const labels = beside ?? [];
      marks.slice(0, MAX_READ).forEach((mark, i) => {
        if (mark instanceof Obj) pairs.push(fromMark(mark));
        else if (isList(mark)) pairs.push({ label: this.lineOr(mark[0]), value: this.given(mark[1]) });
        else pairs.push({ label: this.lineOr(labels[i]), value: this.given(mark) });
      });
      for (const label of labels.slice(marks.length, marks.length + MAX_READ)) pairs.push({ label: this.line(label), value: NOTHING });
    }
    if (pairs.every((pair) => pair.value.text === null)) return null;
    return { pairs, total: Math.max(total, pairs.length) };
  }

  /** Pairs whose values can't share an axis, as they were written. */
  listPairs(pairs, total, heads) {
    this.changed = true;
    this.showing(Math.min(pairs.length, MAX_ROWS), total, 'rows');
    return {
      type: 'table',
      columns: heads.map((head) => head ?? ''),
      rows: pairs.slice(0, MAX_ROWS).map((pair) => makeRow([pair.label, this.fit(pair.value.text ?? '', MAX_TEXT_CHARS)], pair.tone)),
    };
  }

  /** Bars, donut parts and treemap items. */
  amounts(fields, kind) {
    // Bars given the way a line is: one series is bars, more are a table.
    if (fields.has(['series', 'datasets']) && !fields.has(['bars'])) {
      const line = this.lineParts(fields);
      if (!line) return null;
      if (line.series.length > 1 || kind !== 'bar') return this.lineTable(line);
      const series = line.series.pop();
      if (!series) return null;
      const n = Math.min(line.x_labels.length, series.values.length);
      const pairs = series.values.slice(0, n).map((value, i) => ({ label: line.x_labels[i], value, tone: series.tone }));
      return this.drawAmounts(kind, pairs, pairs.length, [line.x_label, line.y_label ?? (series.label || null)], line.unit);
    }
    const wanted = {
      donut: 'parts part slices slice segments data bars items values',
      treemap: 'items item data nodes parts bars values children',
      bar: 'bars bar data items parts values columns series',
    }[kind];
    const read = this.pairs(fields, names(wanted));
    if (!read) return null;
    const x = fields.take(names('x_label x_axis x_title'), isScalar);
    const y = fields.take(names('y_label y_axis y_title'), isScalar);
    const heads = [this.opt(x, MAX_TEXT_CHARS), this.opt(y, MAX_TEXT_CHARS)];
    const unit = this.opt(fields.take(UNIT, isScalar), MAX_SHORT_CHARS);
    return this.drawAmounts(kind, read.pairs, read.total, heads, unit);
  }

  drawAmounts(asked, all, total, heads, given) {
    const usable = all.filter((pair) => pair.value.number).length;
    if (usable * 2 < all.length) return this.listPairs(all, total, heads);
    let unit = units(
      given,
      all.map((pair) => pair.value),
    );
    if (unit === undefined) {
      this.note('Listed, because the values are in different units');
      return this.listPairs(all, total, heads);
    }
    unit = unit === null ? undefined : this.fit(unit, MAX_SHORT_CHARS);
    const what = { donut: 'parts', treemap: 'items' }[asked] ?? 'bars';
    const pairs = all.filter((pair) => pair.value.number);
    const lost = all.filter((pair) => !pair.value.number);
    this.missing(what, lost);
    const value = (pair) => pair.value.number.value;
    const below = pairs.some((pair) => value(pair) < 0);
    const nothing = pairs.every((pair) => value(pair) === 0);
    let kind = asked;
    if (kind === 'donut' && (below || nothing || pairs.length > MAX_PARTS)) kind = 'bar';
    if (kind === 'treemap' && (below || nothing)) kind = 'bar';
    const zeros = pairs.filter((pair) => value(pair) === 0);
    if (kind === 'treemap' && zeros.length === 1) this.note(`${quoted(zeros[0].label)} is 0, so it has no tile`);
    else if (kind === 'treemap' && zeros.length) this.note(`${zeros.length} items are 0, so they have no tile`);
    const shown = kind === 'treemap' ? pairs.filter((pair) => value(pair) !== 0) : pairs;
    const left = pairs.length - shown.length + lost.length;
    if (shown.length > MAX_MARKS || total > all.length) this.showing(Math.min(shown.length, MAX_MARKS), total - left, what);
    const marks = shown.slice(0, MAX_MARKS).map((pair) => ({ label: pair.label, [kind === 'treemap' ? 'weight' : 'value']: value(pair), tone: pair.tone }));
    if (kind === 'donut') return { type: 'donut', parts: marks, unit };
    if (kind === 'treemap') return { type: 'treemap', items: marks, unit };
    this.changed ||= what !== 'bars';
    return { type: 'bar', bars: marks, x_label: heads[0], y_label: heads[1], unit };
  }

  stats(fields) {
    const source = fields.take(names('tiles tile metrics cards kpis stats data items values parts bars'), isNested);
    if (source === undefined) return null;
    const given = listed(source).filter(({ key, value }) => key !== null || value !== null);
    const tiles = [];
    const blank = [];
    for (const { key, value } of given.slice(0, MAX_TILES)) {
      const tile = { label: key === null ? '' : this.fit(key, MAX_TEXT_CHARS), value: '' };
      if (value instanceof Obj) {
        const mark = new Fields(value.members);
        if (key === null) tile.label = this.lineOr(mark.take(LABEL));
        const amount = mark.take(VALUE, isScalar);
        const unit = mark.take(UNIT, isScalar);
        tile.value = this.fit(this.given(amount, unit).text ?? '', MAX_SHORT_CHARS);
        tile.delta = this.opt(mark.take(names('delta change diff')), MAX_SHORT_CHARS);
        const trend = mark.take(names('trend sparkline data history values'), isList);
        if (trend) tile.trend = this.trend(trend, tile.label);
        tile.tone = this.tone(mark);
        this.leave(mark);
      } else if (isList(value)) {
        tile.label = this.lineOr(value[0]);
        tile.value = value.length > 1 ? this.short(value[1]) : '';
      } else tile.value = this.short(value);
      if (!tile.value) {
        blank.push(tile.label);
        tile.value = '—';
      }
      tiles.push(tile);
    }
    if (blank.length === tiles.length) return null;
    if (blank.length === 1 && blank[0]) this.note(`${quoted(blank[0])} had no value`);
    else if (blank.length) this.note(`${count(blank.length, 'figure')} had no value`);
    this.showing(tiles.length, given.length, 'figures');
    return { type: 'stats', tiles };
  }

  trend(node, label) {
    const given = node.slice(0, MAX_READ).map((value) => this.given(value));
    const whole = given.length >= 2 && given.every((value) => value.number) && units(null, given) !== undefined;
    if (!whole) {
      if (given.length) this.note(`The trend of ${quoted(label)} couldn’t be drawn`);
      return undefined;
    }
    // The latest say where it is now.
    if (given.length > MAX_TREND_POINTS) this.note(`The trend of ${quoted(label)} shows its last ${MAX_TREND_POINTS} values`);
    return given.slice(-MAX_TREND_POINTS).map((value) => value.number.value);
  }

  cell(node) {
    if (plainNumber(node)) return node.value;
    if (node instanceof Obj) {
      const fields = new Fields(node.members);
      const inner = fields.take(names('text value label name'), isScalar);
      if (inner !== undefined) {
        this.tone(fields);
        if (!fields.rest().length) return this.cell(inner);
      }
    }
    return isList(node) ? this.fit(words(node, ', ', { left: 4000 }), MAX_TEXT_CHARS) : this.line(node);
  }

  /** A table's columns: each heading, and the names a row may have its cell under. */
  columns(node) {
    if (node === undefined) return [];
    // `{"Plan": "plan"}`: the headings are the keys.
    if (isMap(node)) {
      return node.members.slice(0, MAX_READ_COLUMNS).map(([key, value]) => {
        const name = scalar(value);
        return { head: this.fit(key, MAX_TEXT_CHARS), names: name === null ? [squash(key)] : [squash(key), squash(name)] };
      });
    }
    return items(node)
      .slice(0, MAX_READ_COLUMNS)
      .map((head) => ({
        head: this.heading(head),
        names:
          head instanceof Obj
            ? head.members
                .map(([, value]) => scalar(value))
                .filter((name) => name !== null)
                .map(squash)
            : [squash(said(head))],
      }));
  }

  table(fields) {
    const columns = this.columns(fields.take(names('columns headers column header cols head')));
    const source = fields.take(names('rows row data items body values cells'), isNested);
    if (source === undefined) return null;
    const given = columns.length;
    // One row, written without brackets of its own.
    const single = isList(source) && given > 1 && source.length === given && source.every(isScalar);
    const entries = single ? [{ key: null, value: source }] : listed(source, source instanceof Obj).filter(({ value }) => value !== null);
    const rows = [];
    for (const { key, value } of entries.slice(0, MAX_READ)) {
      let tone;
      const cells = key === null ? [] : [key];
      if (isList(value)) cells.push(...value.slice(0, MAX_READ));
      else if (value instanceof Obj) {
        const row = new Fields(value.members);
        const list = row.take(names('cells values data row'), isList);
        if (list) {
          tone = this.tone(row);
          const label = row.take(names('label name'), isScalar);
          if (label !== undefined) cells.push(label);
          cells.push(...list.slice(0, MAX_READ));
          this.leave(row);
        } else {
          if (!columns.some(({ head }) => TONE.includes(squash(head)))) tone = this.tone(row);
          this.namedCells(row, columns, cells);
        }
      } else cells.push(value);
      rows.push({ cells, tone });
    }
    if (!rows.length) return null;
    const widest = Math.max(...rows.map(({ cells }) => cells.length));
    if (given > 0) {
      const short = rows.filter(({ cells }) => cells.length < given).length;
      if (short === 1) this.note('1 row had fewer cells than there are columns');
      else if (short) this.note(`${short} rows had fewer cells than there are columns`);
      this.changed ||= widest > given;
    }
    const total = Math.max(widest, columns.length);
    if (total === 0) return null;
    const n = Math.min(total, MAX_COLUMNS);
    this.showing(n, total, 'columns');
    const most = Math.min(MAX_ROWS, Math.floor(MAX_TABLE_CELLS / n));
    this.showing(Math.min(rows.length, most), entries.length, 'rows');
    const pad = (list, fill) => Array.from({ length: n }, (_, i) => (i < list.length ? list[i] : fill));
    return {
      type: 'table',
      columns: pad(
        columns.map(({ head }) => head),
        '',
      ),
      rows: rows.slice(0, most).map(({ cells, tone }) =>
        makeRow(
          pad(
            cells.slice(0, n).map((cell) => this.cell(cell ?? null)),
            '',
          ),
          tone,
        ),
      ),
    };
  }

  /** Put a row's cells under the columns they name; a name no column has becomes one. */
  namedCells(row, columns, cells) {
    const first = cells.length;
    while (columns.length < first) columns.push({ head: '', names: [] });
    const members = row.rest().slice(0, MAX_READ_COLUMNS);
    const find = (name) => columns.findIndex((column, i) => i >= first && column.names.includes(name));
    if (members.length === columns.length - first && members.every((m) => find(m.name) < 0)) {
      // As many cells under other names: in the order written.
      cells.push(...members.map((m) => m.value));
      return;
    }
    while (cells.length < columns.length) cells.push(undefined);
    for (const m of members) {
      let at = find(m.name);
      if (at < 0 || cells[at] !== undefined) {
        if (columns.length >= MAX_READ_COLUMNS) continue;
        columns.push({ head: this.fit(m.key, MAX_TEXT_CHARS), names: [m.name] });
        cells.push(undefined);
        at = columns.length - 1;
      }
      cells[at] = m.value;
    }
  }

  heatmap(fields) {
    const x = fields.take(names('x_labels columns x x_label labels'));
    const y = fields.take(names('y_labels y y_label'));
    const source = fields.take(names('values data rows matrix cells value'), isNested);
    if (source === undefined) return null;
    const given = this.opt(fields.take(UNIT, isScalar), MAX_SHORT_CHARS);
    const xLabels = this.headings(x);
    let yLabels = this.headings(y);
    let grid = [];
    const named = [];
    for (const { key, value } of listed(source).slice(0, MAX_READ)) {
      let cells = value;
      let label = key;
      if (value instanceof Obj) {
        const row = new Fields(value.members);
        cells = row.take(names('values data cells'), isList);
        if (cells === undefined) return null;
        const name = row.take(names('label name y title'));
        label = name === undefined ? null : this.line(name);
        this.leave(row);
      }
      if (label !== null) named.push(label);
      grid.push(
        items(cells)
          .slice(0, MAX_READ_COLUMNS)
          .map((cell) => this.given(cell)),
      );
    }
    if (!yLabels.length && named.length === grid.length) yLabels = named.map((label) => this.fit(label, MAX_TEXT_CHARS));
    let w = xLabels.length;
    let h = yLabels.length;
    const fits = (across, down) => grid.length === down && grid.every((row) => row.length === across);
    if (w > 0 && h > 0 && !fits(w, h)) {
      // One row per x label, turned to one per y label; or a flat list, row by row.
      if (fits(h, w)) grid = Array.from({ length: h }, (_, at) => grid.map((row) => row[at]));
      else if (w > 1 && grid.length === w * h && grid.every((row) => row.length === 1)) {
        const flat = grid.map(([cell]) => cell);
        grid = Array.from({ length: h }, (_, at) => flat.slice(at * w, (at + 1) * w));
      }
    }
    w = Math.max(0, w, ...grid.map((row) => row.length));
    h = Math.max(h, grid.length);
    const cells = grid.flat();
    const texts = cells.filter((cell) => cell.text !== null).length;
    if (texts === 0) return null;
    this.changed ||= (w > xLabels.length && xLabels.length > 0) || h > yLabels.length;
    while (xLabels.length < w) xLabels.push('');
    while (yLabels.length < h) yLabels.push('');
    let unit = units(given, cells);
    if (unit === undefined || cells.filter((cell) => cell.number).length * 2 < texts) {
      if (unit === undefined) this.note('Listed, because the values are in different units');
      const series = yLabels.map((label, at) => ({ label, values: grid[at] ?? [] }));
      return this.lineTable({ x_labels: xLabels, series, x_label: null, y_label: null, unit: null });
    }
    unit = unit === null ? undefined : this.fit(unit, MAX_SHORT_CHARS);
    const across = Math.min(w, MAX_HEAT_COLUMNS);
    const down = Math.min(h, Math.floor(MAX_HEAT_CELLS / across));
    this.showing(across, w, 'columns');
    this.showing(down, h, 'rows');
    const values = Array.from({ length: down }, (_, r) => Array.from({ length: across }, (__, c) => grid[r]?.[c]?.number?.value ?? null));
    const gaps = values.flat().filter((cell) => cell === null).length;
    if (gaps === across * down) return null;
    if (gaps) this.note(`${count(gaps, 'cell')} had no value`);
    return { type: 'heatmap', x_labels: xLabels.slice(0, across), y_labels: yLabels.slice(0, down), values, unit };
  }

  /** Everything a line is drawn from, however the series are written. */
  lineParts(fields) {
    const x = fields.take(names('x_labels labels categories x x_label'), isList);
    const line = { x_labels: this.headings(x), series: [] };
    line.x_label = this.opt(fields.take(names('x_label x_axis x_title')), MAX_TEXT_CHARS);
    line.y_label = this.opt(fields.take(names('y_label y_axis y_title')), MAX_TEXT_CHARS);
    line.unit = this.opt(fields.take(UNIT, isScalar), MAX_SHORT_CHARS);
    const source = fields.take(names('series datasets lines line data values points'), isNested);
    if (source === undefined) return null;
    const given = [];
    if (isMap(source) && !hasList(source, POINTS)) {
      if (source.members.every(([, value]) => isList(value))) {
        for (const [key, value] of source.members.slice(0, MAX_READ_COLUMNS)) given.push({ label: this.fit(key, MAX_TEXT_CHARS), values: value });
      } else {
        // One line, as a map from each x label to its value.
        given.push({ label: '', values: source.members.map(([key, value]) => [key, value]) });
      }
    } else {
      const list = items(source);
      const isSeries = (item) => (item instanceof Obj ? hasList(item, POINTS) : isList(item) && item.length === line.x_labels.length && item.every(isScalar));
      if (!list.every(isSeries)) given.push({ label: '', values: list });
      else {
        for (const item of list.slice(0, MAX_READ_COLUMNS)) {
          if (isList(item)) {
            given.push({ label: '', values: item });
            continue;
          }
          const mark = new Fields(item.members);
          const values = mark.take(POINTS, isList);
          const label = this.lineOr(mark.take(LABEL));
          const tone = this.tone(mark);
          this.leave(mark);
          given.push({ label, values, tone });
        }
        this.showing(given.length, list.length, 'lines');
      }
    }
    if (!given.length) return null;
    const total = Math.max(...given.map(({ values }) => values.length));
    this.showing(Math.min(total, MAX_READ), total, 'points');
    if (!given.some(({ values }) => values.some(isNested))) {
      line.series = given.map(({ label, values, tone }) => ({ label, values: values.slice(0, MAX_READ).map((value) => this.given(value)), tone }));
      return line;
    }
    // Points that carry their own x.
    const one = given.length === 1 && !line.x_labels.length;
    const places = new Map();
    line.x_labels.forEach((label, at) => places.has(label) || places.set(label, at));
    let crowded = 0;
    for (const { label, values: list, tone } of given) {
      const values = [];
      for (const point of list.slice(0, MAX_READ)) {
        let at;
        let value;
        if (point instanceof Obj) {
          const mark = new Fields(point.members);
          at = mark.take(names('x label name date time month day week year quarter category t'));
          value = mark.take(VALUE, isScalar);
          if (value === undefined) return null;
          this.leave(mark);
        } else if (isList(point) && point.length > 1) [at, value] = point;
        else return null;
        const name = this.lineOr(at);
        let place = one ? undefined : places.get(name);
        if (place === undefined) {
          place = line.x_labels.push(name) - 1;
          places.set(name, place);
        }
        while (values.length <= place) values.push(NOTHING);
        if (values[place].text !== null) crowded++;
        else values[place] = this.given(value);
      }
      line.series.push({ label, values, tone });
    }
    if (crowded === 1) this.note('1 point shares its place with another and isn’t shown');
    else if (crowded) this.note(`${crowded} points share their place with others and aren’t shown`);
    if (!one && x === undefined) {
      // Lines that start at different places: their axis in its own order, where it has one.
      const order = orderOf(line.x_labels);
      if (order) {
        line.x_labels = order.map((at) => line.x_labels[at]);
        for (const series of line.series) series.values = order.map((at) => series.values[at] ?? NOTHING);
      } else for (const series of line.series) while (series.values.length < line.x_labels.length) series.values.push(NOTHING);
    }
    return line;
  }

  drawLine(fields) {
    const area = fields.take(names('area filled'), isFlag) === true;
    const line = this.lineParts(fields);
    if (!line) return null;
    const n = width(line);
    const cells = line.series.flatMap(({ values }) => values);
    const texts = cells.filter((value) => value.text !== null).length;
    if (texts === 0 || n === 0) return null;
    if (cells.filter((value) => value.number).length * 2 < texts) return this.lineTable(line);
    let unit = units(line.unit, cells);
    if (unit === undefined) {
      this.note('Listed, because the values are in different units');
      return this.lineTable(line);
    }
    unit = unit === null ? undefined : this.fit(unit, MAX_SHORT_CHARS);
    const drawable = ({ values }) => values.some((value) => value.number);
    const series = line.series.filter(drawable);
    const empty = line.series.filter((s) => !drawable(s));
    if (empty.length === 1 && empty[0].label) this.note(`${quoted(empty[0].label)} had no values`);
    else if (empty.length) this.note(`${count(empty.length, 'line')} had no values`);
    if (n === 1) {
      // One point makes no line: its figures.
      this.changed = true;
      this.showing(Math.min(series.length, MAX_TILES), series.length, 'figures');
      const tiles = series.slice(0, MAX_TILES).map(({ label, values: [value], tone }) => ({
        label: this.fit([label, line.x_labels[0] ?? ''].filter(Boolean).join(' · '), MAX_TEXT_CHARS),
        value: this.fit(unit && !value.number.unit ? withUnit(value.text, unit) : value.text, MAX_SHORT_CHARS),
        tone,
      }));
      return { type: 'stats', tiles };
    }
    const unnamed = n - line.x_labels.length;
    if (unnamed > 0 && line.x_labels.length) this.note(`${count(unnamed, 'point')} had no x label`);
    this.changed ||= unnamed > 0;
    const across = Math.min(n, MAX_LINE_POINTS);
    this.showing(across, n, 'points');
    this.showing(Math.min(series.length, MAX_SERIES), series.length, 'lines');
    const out = series.slice(0, MAX_SERIES).map(({ label, values, tone }) => ({ label, values: Array.from({ length: across }, (_, i) => values[i]?.number?.value ?? null), tone }));
    const gaps = out.flatMap(({ values }) => values).filter((value) => value === null).length;
    if (gaps === across * out.length) return null;
    if (gaps) this.note(`${count(gaps, 'point')} had no value`);
    return {
      type: 'line',
      x_labels: Array.from({ length: across }, (_, i) => line.x_labels[i] ?? ''),
      series: out,
      area,
      x_label: line.x_label,
      y_label: line.y_label,
      unit,
    };
  }

  /** Lines as the table behind them, each value as it was written. */
  lineTable(line) {
    this.changed = true;
    const n = width(line);
    const across = Math.min(line.series.length, MAX_COLUMNS - 1);
    this.showing(across + 1, line.series.length + 1, 'columns');
    const down = Math.min(n, MAX_ROWS, Math.floor(MAX_TABLE_CELLS / (across + 1)));
    this.showing(down, n, 'rows');
    const series = line.series.slice(0, across);
    // What the values are of, which the axis would have said.
    if (line.y_label && series.length === 1 && !series[0].label) series[0] = { ...series[0], label: line.y_label };
    else if (line.y_label) this.note(`Values: ${line.y_label}`);
    const heads = series.map(({ label }) => (line.unit ? (label ? `${label} (${line.unit})` : line.unit) : label));
    return {
      type: 'table',
      columns: [line.x_label ?? '', ...heads].map((head) => this.fit(head, MAX_TEXT_CHARS)),
      rows: Array.from({ length: down }, (_, at) => ({
        cells: [
          line.x_labels[at] ?? '',
          ...series.map(({ values }) => {
            const { text, number } = values[at] ?? NOTHING;
            return number && !number.unit ? number.value : this.fit(text ?? '', MAX_TEXT_CHARS);
          }),
        ],
      })),
    };
  }

  timeline(fields) {
    const source = fields.take(names('events event phases milestones milestone tasks items data'), isNested);
    if (source === undefined) return null;
    let unit = this.opt(fields.take(UNIT, isScalar), MAX_SHORT_CHARS);
    const own = source instanceof Obj && new Fields(source.members).has(names('start begin from date time'));
    const entries = listed(source, isMap(source) && !own);
    const all = [];
    const point = (node) => {
      const given = this.given(node);
      return given.text === null ? null : given;
    };
    for (const { key, value } of entries.slice(0, MAX_READ)) {
      const event = { label: key === null ? '' : this.fit(key, MAX_TEXT_CHARS), start: null, end: null, lane: null };
      if (value instanceof Obj) {
        const mark = new Fields(value.members);
        if (key === null) event.label = this.lineOr(mark.take(names('label name title event task phase milestone text')));
        event.start = point(mark.take(names('start begin from date time at when start_date day'), isScalar));
        event.end = point(mark.take(names('end until through to finish end_date'), isScalar));
        if (!event.end) {
          const length_ = mark.take(names('duration length'), isScalar);
          if (length_ !== undefined) {
            event.end = after(event.start, this.given(length_));
            if (!event.end) this.unused.push('duration');
          }
        }
        event.lane = this.opt(mark.take(names('lane track swimlane group')), MAX_SHORT_CHARS);
        event.tone = this.tone(mark);
        this.leave(mark);
      } else if (isList(value)) {
        const list = [...value];
        if (key === null) event.label = this.lineOr(list.shift());
        event.start = point(list[0]);
        event.end = point(list[1]);
      } else if (key !== null) event.start = point(value);
      else event.label = this.line(value);
      all.push(event);
    }
    let events = all.filter((event) => event.start);
    const lost = all.filter((event) => !event.start);
    if (!events.length) return null;
    if (lost.length === 1 && lost[0].label) this.note(`${quoted(lost[0].label)} had no start, so it isn’t shown`);
    else if (lost.length) this.note(`${count(lost.length, 'event')} had no start`);
    this.showing(Math.min(events.length, MAX_EVENTS), entries.length - lost.length, 'events');
    events = events.slice(0, MAX_EVENTS);
    const lanes = new Set(events.map((event) => event.lane).filter((lane) => lane !== null));
    if (lanes.size > MAX_LANES) {
      this.note(`Its ${lanes.size} lanes aren’t shown`);
      for (const event of events) event.lane = null;
    }
    const ends = events.flatMap((event) => [event.start, event.end]).filter(Boolean);
    const numeric = ends.every((given) => given.number);
    let ticks = [];
    const node = fields.take(names('ticks tick'));
    if (typeof node === 'string' && numeric && unit === null) unit = this.fit(node, MAX_SHORT_CHARS) || null;
    else if (typeof node === 'string' && unit !== null && sameUnit(unit, node)) {
      // Said twice.
    } else if (isList(node)) {
      const seen = new Set(node.slice(0, MAX_READ).map((tick) => this.fit(this.heading(tick), MAX_SHORT_CHARS)));
      ticks = [...seen];
    } else if (node !== undefined) this.unused.push('ticks');
    const ends_ = ends.map((given) => this.fit(given.text, MAX_SHORT_CHARS));
    const done = (event, start, end) => ({ label: event.label, start, end: end ?? undefined, lane: event.lane ?? undefined, tone: event.tone });
    if (numeric && !ends_.some((name) => ticks.includes(name))) {
      if (ticks.length) this.unused.push('ticks');
      const one = units(unit, ends);
      if (one === undefined) {
        this.note('Listed, because the times are in different units');
        return this.listEvents(events, null);
      }
      return {
        type: 'timeline',
        events: events.map((event) => done(event, ...this.inOrder(event.label, event.start.number.value, event.end ? event.end.number.value : null))),
        unit: one === null ? undefined : this.fit(one, MAX_SHORT_CHARS),
      };
    }
    // Named places on an axis: the ticks', or the endpoints themselves in their order.
    const place = (list, name) => {
      const at = list.indexOf(name);
      return at >= 0 ? at : list.findIndex((tick) => squash(tick) === squash(name));
    };
    const name = (given) => (given ? this.fit(given.text, MAX_SHORT_CHARS) : null);
    if (!ticks.length) {
      ticks = [...new Set(ends_)];
      const order = orderOf(ticks);
      if (order) {
        const sorted = order.map((at) => ticks[at]);
        // "Nov" to "Feb" crosses a year; its events say so by how they're written.
        const backwards = events.some((event) => event.end && place(sorted, name(event.end)) < place(sorted, name(event.start)));
        if (!backwards) ticks = sorted;
      }
    } else if (ends_.some((end) => place(ticks, end) < 0)) {
      // Dates the axis left out still have their place on it.
      const more = [...ticks];
      for (const end of ends_) if (place(more, end) < 0) more.push(end);
      const order = orderOf(more);
      if (order) ticks = order.map((at) => more[at]);
    }
    const unplaced = () => {
      if (node !== undefined) this.unused.push('ticks');
      return this.listEvents(events, unit);
    };
    if (ticks.length > MAX_TICKS) return unplaced();
    const out = [];
    const off = [];
    for (const event of events) {
      const [start, end] = [name(event.start), name(event.end)];
      const from = place(ticks, start);
      const to = end === null ? null : place(ticks, end);
      if (from < 0 || to === -1) {
        off.push([event.label, from < 0 ? start : end]);
        continue;
      }
      const [first, last] = this.inOrder(event.label, from, to);
      out.push(done(event, ticks[first], last === null ? null : ticks[last]));
    }
    if (out.length * 2 < events.length || !out.length) return unplaced();
    if (off.length === 1) this.note(`${quoted(off[0][0])} isn’t shown: ${quoted(off[0][1])} isn’t on its axis`);
    else if (off.length) this.note(`${off.length} events aren’t on the axis`);
    return { type: 'timeline', events: out, ticks, unit: unit ?? undefined };
  }

  listEvents(events, unit) {
    this.changed = true;
    const ends = events.some((event) => event.end);
    const lanes = events.some((event) => event.lane !== null);
    const text = (given) => this.fit(given ? withUnit(given.text, unit) : '', MAX_TEXT_CHARS);
    return {
      type: 'table',
      columns: ['Event', 'Start', ...(ends ? ['End'] : []), ...(lanes ? ['Lane'] : [])],
      rows: events.map((event) =>
        makeRow([event.label, text(event.start), ...(ends ? [text(event.end)] : []), ...(lanes ? [event.lane ?? ''] : [])], event.tone),
      ),
    };
  }

  /** An event's two ends, first one first. */
  inOrder(label, start, end) {
    if (end === null || end >= start) return [start, end];
    this.note(`${quoted(label)} was written end first`);
    return [end, start];
  }

  flow(fields) {
    const written = (node) => !(node instanceof Num) && !isFlag(node);
    const nodes = fields.take(names('nodes node steps boxes states'), written);
    const edges = fields.take(names('edges edge links connections arrows transitions'), written);
    const boxes = [];
    const nodeEntries = nodes === undefined ? [] : listed(nodes, isMap(nodes) && !new Fields(nodes.members).has(['id']));
    let total = nodeEntries.length;
    for (const { key, value } of nodeEntries.slice(0, MAX_READ)) {
      if (value === null) {
        total--;
        continue;
      }
      const node = { label: '' };
      let name = key === null ? undefined : trim(key);
      if (value instanceof Obj) {
        const mark = new Fields(value.members);
        if (name === undefined) {
          const id = mark.take(['id', 'key'], isScalar);
          if (id !== undefined) name = said(id);
        }
        node.label = this.lineOr(mark.take(names('label name title text')));
        node.detail = this.opt(mark.take(DETAIL), MAX_TEXT_CHARS);
        node.group = this.opt(mark.take(names('group cluster lane')), MAX_SHORT_CHARS);
        node.tone = this.tone(mark);
        this.leave(mark);
      } else node.label = this.line(value);
      if (!node.label) node.label = this.fit(name ?? '', MAX_TEXT_CHARS);
      name ??= node.label;
      const twin = boxes.find((other) => other.name === name);
      if (twin) {
        if (twin.node.label === node.label && (twin.node.detail ?? null) === (node.detail ?? null)) continue;
        this.note(`Two boxes are called ${quoted(name)}; its arrows are drawn to ${quoted(twin.node.label)}`);
      }
      boxes.push({ name, node });
    }
    // Arrows as [from, to, label], whatever they were written as.
    const arrows = [];
    const loose = [];
    const edgeEntries = edges === undefined ? [] : listed(edges, edges instanceof Obj && !new Fields(edges.members).has(names('from to source target')));
    for (const { key, value } of edgeEntries.slice(0, MAX_READ)) {
      let from = key === null ? '' : trim(key);
      let to = [];
      let label = null;
      if (value === null) continue;
      if (value instanceof Obj) {
        const mark = new Fields(value.members);
        if (key === null) {
          const node = mark.take(names('from source src start'));
          from = node === undefined ? '' : said(node);
        }
        const node = mark.take(names('to target dst dest end'));
        if (node !== undefined) to = items(node).map(said);
        label = this.opt(mark.take(names('label text name title')), MAX_SHORT_CHARS);
        this.leave(mark);
      } else if (isList(value) && key === null) {
        from = value.length ? said(value[0]) : '';
        to = value.slice(1, 2).map(said);
        label = this.opt(value[2], MAX_SHORT_CHARS);
      } else if (key !== null) to = items(value).map(said);
      else {
        // "a -> b -> c"
        const text = said(value).replaceAll('-->', '→').replaceAll('->', '→').replaceAll('=>', '→');
        const chain = text.split('→').map(trim);
        for (let i = 1; i < chain.length; i++) arrows.push([chain[i - 1], chain[i], null]);
        if (chain.length < 2) loose.push(text);
        continue;
      }
      to = to.filter(Boolean);
      if (!from || !to.length) loose.push(to[0] ?? from);
      else for (const end of to) arrows.push([from, end, label]);
    }
    if (loose.length === 1 && loose[0]) this.note(`An arrow names only one end: ${quoted(loose[0])}`);
    else if (loose.length) this.note(`${count(loose.length, 'arrow')} didn’t name both ends`);
    const find = (end) => {
      const name = trim(end);
      let at = boxes.findIndex((box) => box.name === name);
      if (at < 0) at = boxes.findIndex((box) => box.node.label === name);
      if (at >= 0) return at;
      // It's named, so it's drawn.
      total++;
      return boxes.push({ name, node: { label: this.fit(name, MAX_TEXT_CHARS) } }) - 1;
    };
    const joined = new Map();
    let lost = 0;
    for (const [fromName, toName, label] of arrows.slice(0, MAX_READ)) {
      const from = find(fromName);
      const to = find(toName);
      if (from === to) {
        this.note(`${quoted(boxes[from].node.label)} also leads to itself`);
        continue;
      }
      if (Math.max(from, to) >= MAX_FLOW_NODES) {
        lost++;
        continue;
      }
      const twin = joined.get(`${from} ${to}`);
      if (!twin) joined.set(`${from} ${to}`, { from, to, label });
      // The same arrow again: one arrow, with all that was said on it.
      else if (twin.label === null) twin.label = label;
      else if (label !== null && label !== twin.label) twin.label = this.fit(`${twin.label}, ${label}`, MAX_SHORT_CHARS);
    }
    if (!boxes.length) return null;
    this.showing(Math.min(boxes.length, MAX_FLOW_NODES), Math.max(total, boxes.length), 'boxes');
    this.showing(Math.min(joined.size, MAX_FLOW_EDGES), joined.size + lost, 'arrows');
    const shown = boxes.slice(0, MAX_FLOW_NODES);
    // Ids are never shown: kept where they can be, made up where they can't.
    const ids = [];
    shown.forEach(({ name }, at) => {
      const usable = /^[A-Za-z0-9_-]{1,48}$/.test(name) && !ids.includes(name);
      let id = usable ? name : `n${at + 1}`;
      while (!usable && (ids.includes(id) || shown.some((box) => box.name === id))) id += '_';
      ids.push(id);
    });
    return {
      type: 'flow',
      nodes: shown.map(({ node }, at) => ({ id: ids[at], ...node })),
      edges: [...joined.values()].slice(0, MAX_FLOW_EDGES).map(({ from, to, label }) => ({ from: ids[from], to: ids[to], label })),
    };
  }

  layers(fields) {
    const source = fields.take(names('layers layer tiers stack levels items data'), isNested);
    if (source === undefined) return null;
    const entries = listed(source).filter(({ key, value }) => key !== null || value !== null);
    const layers = [];
    for (const { key, value } of entries.slice(0, MAX_LAYERS)) {
      const layer = { label: key === null ? '' : this.fit(key, MAX_TEXT_CHARS), items: [] };
      let inside;
      if (value instanceof Obj) {
        const mark = new Fields(value.members);
        if (key === null) layer.label = this.lineOr(mark.take(names('label name title text layer')));
        layer.detail = this.opt(mark.take(DETAIL), MAX_TEXT_CHARS);
        inside = mark.take(names('items item contents components includes children parts'));
        layer.tone = this.tone(mark);
        this.leave(mark);
      } else if (key === null) layer.label = this.line(value);
      else if (isList(value)) inside = value;
      else layer.detail = this.opt(value, MAX_TEXT_CHARS);
      if (inside !== undefined) {
        const given = items(inside).filter((item) => item !== null);
        layer.items = given.slice(0, MAX_LAYER_ITEMS).map((item) => this.fit(this.heading(item), MAX_SHORT_CHARS));
        if (given.length > MAX_LAYER_ITEMS) this.note(`Showing ${MAX_LAYER_ITEMS} of ${given.length} items in ${quoted(layer.label)}`);
      }
      layers.push(layer);
    }
    this.showing(layers.length, entries.length, 'layers');
    return layers.length ? { type: 'layers', layers } : null;
  }

  mockup(fields) {
    const source = fields.take(names('nodes node children root screen layout content items'), (node) => node !== true);
    if (source === undefined) return null;
    const mock = { drawn: 0, over: 0, flat: false };
    const nodes = [];
    for (const node of items(source)) this.mock(node, 1, false, mock, nodes);
    if (!nodes.length) return null;
    this.showing(mock.drawn, mock.drawn + mock.over, 'pieces');
    if (mock.flat) this.note('Boxes nested too deep are drawn flat');
    return { type: 'mockup', nodes };
  }

  /** Draw one node of a mockup into `out`: what it is, or the nearest thing that can hold what
   * it says. */
  mock(node, depth, framed, mock, out) {
    const leaf = (kind, text, value) => ({ kind, text: text ?? undefined, value: value ?? undefined, children: [] });
    const push = (made, into = out) => {
      if (mock.drawn >= MAX_MARKS) {
        mock.over++;
        return;
      }
      mock.drawn++;
      into.push(made);
    };
    if (node === null) return;
    if (isList(node)) {
      for (const child of node) this.mock(child, depth, framed, mock, out);
      return;
    }
    if (!(node instanceof Obj)) {
      push(leaf('text', this.line(node)));
      return;
    }
    const fields = new Fields(node.members);
    const word = (value) => (value === undefined ? undefined : said(value));
    const written = word(fields.take(['kind', 'type'], isScalar));
    const device = word(fields.take(['device'], isScalar));
    const children = items(fields.take(names('children child items nodes tabs rows options'), isNested) ?? fields.take(['content', 'body'], isNested) ?? []);
    const sayable = (value) => !(value instanceof Obj);
    const text = this.opt(fields.take(names('text label name title body content placeholder'), sayable), MAX_TEXT_CHARS);
    const value = this.opt(fields.take(names('value state checked active selected'), sayable), MAX_TEXT_CHARS);
    const tone = this.tone(fields);
    this.leave(fields);
    const named = written === undefined ? undefined : MOCK_NAMES.get(squash(written));
    const shape = DEVICE_NAMES.get(squash(device ?? written ?? ''));
    let kind = named;
    if (!kind) {
      if (device !== undefined || shape) kind = 'frame';
      else if (children.length) kind = 'column';
      else if (text !== null || value !== null) kind = 'text';
      else {
        // Something to look at that Trek has no drawing of: a place for it, by its name.
        if (written !== undefined) push(leaf('image', this.fit(written, MAX_TEXT_CHARS)));
        return;
      }
    }
    if (kind === 'frame' && framed) kind = 'card';
    const made = { ...leaf(kind, text, value), tone };
    const inner = (into, deeper, inFrame) => {
      for (const child of children) this.mock(child, deeper, inFrame, mock, into);
    };
    if (kind === 'tabs') {
      this.mockTabs(made, children, depth, framed, mock, out, push, leaf);
      return;
    }
    if (MOCK_CONTAINERS.includes(kind)) {
      const first = [];
      if (kind === 'row' || kind === 'column') {
        if (text !== null) first.push(text);
        made.text = undefined;
      }
      if (value !== null) first.push(value);
      made.value = undefined;
      if (kind === 'frame') made.device = shape ?? 'window';
      if (depth >= MAX_MOCK_DEPTH && (children.length || first.length)) {
        // Too deep for another box: what's in it, without it.
        mock.flat = true;
        for (const line of [made.text, ...first]) if (line !== undefined) push(leaf('text', line));
        inner(out, depth, framed);
        return;
      }
      const room = mock.drawn < MAX_MARKS;
      mock[room ? 'drawn' : 'over']++;
      for (const line of first) push(leaf('text', line), made.children);
      inner(made.children, depth + 1, framed || kind === 'frame');
      if (room) out.push(made);
      return;
    }
    switch (kind) {
      case 'text':
      case 'button':
      case 'badge':
      case 'input':
      case 'avatar':
        if (made.text === undefined) {
          made.text = made.value ?? '';
          made.value = undefined;
        }
        if (kind === 'avatar' && made.value !== undefined) {
          made.value = undefined;
          this.unused.push('value');
        }
        break;
      case 'metric':
        made.text ??= '';
        if (made.value === undefined) {
          this.note(`${quoted(made.text)} had no value`);
          made.value = '—';
        }
        break;
      case 'toggle': {
        made.text ??= '';
        if (made.value === undefined) break;
        const state = squash(made.value);
        if (['on', 'true', 'yes', 'checked', '1', 'enabled'].includes(state)) made.value = 'on';
        else if (['off', 'false', 'no', 'unchecked', '0', 'disabled'].includes(state)) made.value = 'off';
        else {
          this.note(`${quoted(made.text)} is neither on nor off: ${quoted(made.value)}`);
          made.value = undefined;
        }
        break;
      }
      case 'progress':
        if (made.value === undefined || progressFraction(made.value) === null) {
          // No share of a whole to fill: its words.
          this.note('A progress bar had no percentage');
          made.kind = 'text';
          made.text = this.fit([made.text, made.value].filter((part) => part !== undefined).join(': '), MAX_TEXT_CHARS);
          made.value = undefined;
        }
        break;
      case 'image':
        if (made.value !== undefined) {
          const state = squash(made.value);
          made.value = IMAGE_SHAPES.find((name) => name === state);
          if (made.value === undefined) this.note('Pictures in a mockup are placeholders');
        }
        break;
      case 'divider': {
        const beside = [made.text, made.value].filter((part) => part !== undefined);
        push({ ...made, text: undefined, value: undefined });
        for (const line of beside) push(leaf('text', line));
        inner(out, depth, framed);
        return;
      }
    }
    push(made);
    // A leaf holds nothing: what was put in it comes after it.
    inner(out, depth, framed);
  }

  mockTabs(made, children, depth, framed, mock, out, push, leaf) {
    const active = made.value;
    if (made.text !== undefined) push(leaf('text', made.text));
    made.text = undefined;
    made.value = undefined;
    const inside = [];
    for (const child of children.slice(0, MAX_TABS)) {
      let label;
      let within;
      if (child instanceof Obj) {
        const tab = new Fields(child.members);
        label = tab.take(names('text label name title'), isScalar);
        within = tab.take(names('children content nodes items'), isNested);
        label ??= tab.take(['value'], isScalar);
      }
      if (label !== undefined) label = said(label);
      else label = within === undefined ? said(child) : '';
      made.children.push(leaf('text', this.fit(label, MAX_TEXT_CHARS)));
      if (within !== undefined) inside.push(within);
    }
    this.showing(made.children.length, children.length, 'tabs');
    if (active !== undefined) {
      made.value = made.children.map((tab) => tab.text).find((tab) => tab === active || squash(tab) === squash(active));
      if (made.value === undefined) this.note(`${quoted(active)} isn’t one of its tabs`);
    }
    const n = made.children.length;
    if (n > 0) {
      if (mock.drawn + n + 1 > MAX_MARKS || depth >= MAX_MOCK_DEPTH) mock.over += n + 1;
      else {
        mock.drawn += n + 1;
        out.push(made);
      }
    }
    for (const node of inside) this.mock(node, depth, framed, mock, out);
  }

  /** Any other JSON: a table of its own keys and values. */
  outline(members) {
    this.changed = true;
    const records = (node) => isList(node) && node.length > 0 && node.every(isNested);
    const rowsOf = (node) => {
      const { unused } = this;
      this.unused = [];
      const made = this.table(new Fields([['rows', node]]));
      this.unused = unused;
      return made;
    };
    const lists = members.filter((m) => records(m.value));
    const plain = members.filter((m) => !records(m.value));
    // One list of records is a table, with what else there is said beside it.
    if (lists.length === 1 && plain.length <= 3 && plain.every((m) => isScalar(m.value) && length(said(m.value)) <= MAX_SHORT_CHARS)) {
      const made = rowsOf(lists[0].value);
      if (made) {
        for (const { key, value } of plain) if (said(value)) this.note(`${trim(key)}: ${said(value)}`);
        return made;
      }
    }
    // Records under names of their own.
    if (members.length > 1 && members.every(({ value }) => value instanceof Obj && value.members.length > 0 && value.members.every(([, v]) => isScalar(v)))) {
      const made = rowsOf(new Obj(members.map(({ key, value }) => [key, value])));
      if (made) return made;
    }
    const rows = [];
    let total = 0;
    const walk = (path, node, depth) => {
      const join = (key) => (!path ? key : !key ? path : `${path} › ${key}`);
      let nested = [];
      if (node instanceof Obj) nested = node.members.map(([key, value]) => [trim(key), value]);
      else if (isList(node) && node.some(isNested)) nested = node.map((value, at) => [String(at + 1), value]);
      if (!nested.length || depth >= 8) {
        total++;
        if (rows.length < MAX_ROWS) rows.push([path, words(node, ', ', { left: 4000 })]);
        return;
      }
      for (const [key, value] of nested) walk(join(key), value, depth + 1);
    };
    for (const { key, value } of members) walk(trim(key), value, 0);
    if (rows.every(([, value]) => !value)) return null;
    this.showing(rows.length, total, 'entries');
    // Values with no names of their own take one column.
    const named = rows.some(([key]) => key);
    return {
      type: 'table',
      columns: named ? ['', ''] : [''],
      rows: rows.map(([key, value]) => ({ cells: [...(named ? [key] : []), value || 'none'].map((cell) => this.fit(cell, MAX_TEXT_CHARS)) })),
    };
  }

  plain(input) {
    this.changed = true;
    const text = take(trim(input), MAX_PLAIN_CHARS + 1).replace(/\p{Cc}/gu, (c) => (c === '\n' ? c : ' '));
    const lines = text.split('\n');
    let out = lines.slice(0, MAX_PLAIN_LINES).join('\n');
    if (lines.length > MAX_PLAIN_LINES || length(out) > MAX_PLAIN_CHARS) {
      out = take(out, MAX_PLAIN_CHARS);
      this.note('Only the beginning is shown');
    }
    return { type: 'text', text: out };
  }

  build(kind, fields) {
    switch (kind) {
      case 'bar':
      case 'donut':
      case 'treemap':
        return this.amounts(fields, kind);
      case 'line':
        return this.drawLine(fields);
      default:
        return this[kind](fields);
    }
  }

  draw(reading, payload, head) {
    // The object that is the picture: alone in a list, or under one name of its own.
    let { root } = reading;
    for (let i = 0; i < 4; i++) {
      if (isList(root) && root.length === 1 && isNested(root[0])) [root] = root;
      else if (
        root instanceof Obj &&
        root.members.length === 1 &&
        root.members[0][1] instanceof Obj &&
        !COLLECTIONS.includes(squash(root.members[0][0])) &&
        new Fields(root.members[0][1].members).has(['type', ...COLLECTIONS])
      ) {
        [[, root]] = root.members;
      } else break;
      this.changed = true;
    }
    let members;
    if (root instanceof Obj) {
      // `data` around the picture's own fields, as chart libraries have it.
      members = root.members.flatMap(([key, value]) =>
        value instanceof Obj && ['data', 'chart', 'spec'].includes(squash(key)) && new Fields(value.members).has(COLLECTIONS) && !looksLikeMark(value) ? value.members : [[key, value]],
      );
    } else if (isList(root) && root.length) {
      this.changed = true;
      members = [['', root]];
    } else {
      if (!trim(payload)) this.note('This block is empty');
      return this.plain(payload);
    }
    const fields = new Fields(members);
    if (!fields.members.length) {
      if (reading.extra) return this.plain(payload);
      if (!reading.cut) this.note('This block has no data');
      return this.plain('');
    }
    const version = fields.take(['version'], isScalar);
    if (version !== undefined) this.changed ||= !(version instanceof Num && version.value === 1) && scalar(version) !== '1';
    // Words, or a list of them: an object there is data, which is listed with the rest.
    const says = (node) => said(node) !== '' && !(node instanceof Obj) && !(isList(node) && node.some(isNested));
    head.title = this.lineOr(fields.take(names('title name heading'), says));
    head.summary = this.lineOr(fields.take(names('summary description subtitle caption'), says));
    // Reuse what was given; a title is never made up.
    if (!head.title && !head.summary) this.changed = true;
    head.title ||= head.summary;
    head.summary ||= head.title;
    let asked = fields.take(['type'], isScalar);
    asked ??= fields.take(names('kind chart chart_type'), (node) => typeof node === 'string' && TYPE_NAMES.has(squash(node)));
    asked = asked === undefined ? '' : said(asked);
    const kind = asked ? TYPE_NAMES.get(squash(asked)) : undefined;
    const fitting = kindsThatFit(fields);
    if (!kind) this.changed ||= asked !== '' || fitting.length !== 1;
    const tries = [...new Set(kind ? [kind, ...fitting] : fitting)];
    for (const [at, name] of tries.entries()) {
      const attempt = new Salvage(this);
      attempt.changed ||= at > 0;
      const own = fields.copy();
      const content = attempt.build(name, own);
      if (!content) continue;
      attempt.leave(own);
      if (content.type === 'line' && squash(asked).startsWith('area')) content.area = true;
      Object.assign(this, attempt);
      return content;
    }
    const content = this.outline(fields.rest());
    if (content) {
      if (asked && !kind) this.note(`Listed, because there’s no ${quoted(asked)} picture`);
      return content;
    }
    if (reading.extra && !head.title) return this.plain(payload);
    if (!reading.cut) this.note('This block has no data');
    return this.plain('');
  }
}

const width = (line) => Math.max(0, line.x_labels.length, ...line.series.map(({ values }) => values.length));

/** `start` and a length of the same unit. */
function after(start, span) {
  if (!start?.number || !span.number) return null;
  const { unit } = start.number;
  if (unit && span.number.unit && !sameUnit(unit, span.number.unit)) return null;
  const value = start.number.value + span.number.value;
  return { text: withUnit(String(value), unit), number: { value, unit } };
}

/** The kinds an object's own fields fit, most telling first. */
function kindsThatFit(fields) {
  const has = (text) => fields.has(names(text));
  const markHas = (name, keys) => {
    const found = fields.members.find((m) => m.name === name);
    return found !== undefined && items(found.value).some((mark) => mark instanceof Obj && new Fields(mark.members).has(keys));
  };
  const edges = has('edges links connections arrows');
  const mockup = !edges && markHas('nodes', ['kind']);
  const fits = [
    ['mockup', mockup],
    ['flow', edges || (has('nodes') && !mockup)],
    ['bar', has('bars')],
    ['donut', has('parts slices segments')],
    ['stats', has('tiles tile kpis metrics')],
    ['heatmap', has('y_labels') && has('values data')],
    ['line', has('series datasets')],
    ['table', has('columns rows headers')],
    ['timeline', has('events event phases milestones')],
    ['layers', has('layers tiers')],
    ['treemap', markHas('items', ['weight', 'value', 'size'])],
    ['bar', has('x_labels labels categories') && has('values data')],
  ];
  return [...new Set(fits.filter(([, yes]) => yes).map(([kind]) => kind))];
}

/** Drop what isn't there, so that what's left is the visualization as the schema has it. */
function tidy(value) {
  if (Array.isArray(value)) return value.map(tidy);
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value)
      .filter(([, v]) => v !== undefined)
      .map(([k, v]) => [k, tidy(v)]),
  );
}

/** What `payload` draws when it isn't exactly the schema: the visualization, the notes to show
 * under it, the whole of any text cut to fit, and whether it is what was asked for. */
export function salvage(payload, reading = lenient(payload)) {
  const s = new Salvage();
  const head = { title: '', summary: '' };
  const drawn = s.draw(reading, payload, head);
  // A field the schema leaves out when it's blank.
  for (const key of ['x_label', 'y_label', 'unit']) if (drawn[key] === null) delete drawn[key];
  for (const marks of [drawn.tiles, drawn.nodes, drawn.edges, drawn.layers]) {
    for (const mark of marks ?? []) for (const key of ['delta', 'detail', 'group', 'label']) if (mark[key] === null) delete mark[key];
  }
  if (reading.cut) s.note('Cut off partway, so the end is missing');
  if (reading.deep) s.note('What was nested too deep isn’t shown');
  if (reading.extra && drawn.type !== 'text') s.note('There was more text around it');
  if (s.unused.length) {
    const keys = s.unused.slice(0, 4).map(quoted);
    if (s.unused.length > 4) keys.push(`${s.unused.length - 4} more`);
    s.note(`Not shown: ${keys.join(', ')}`);
  }
  if (s.notes.length > MAX_NOTES) {
    const more = s.notes.length - (MAX_NOTES - 1);
    s.notes.length = MAX_NOTES - 1;
    s.note(`${more} other things were left out`);
  }
  const { type, ...content } = tidy(drawn);
  return {
    viz: { version: VERSION, title: head.title, summary: head.summary, type, ...content },
    notes: s.notes,
    whole: s.whole,
    asAsked: !s.changed && !s.notes.length && !s.whole.length,
  };
}

// ---------------------------------------------------------------------------------------------
// A tutor's question, in its words

/** What a question's field is, by its name: `key` gives the answer away, `about` isn't part of
 * the question. */
function questionField(written) {
  const name = written.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
  if (/^(prompt|question|text|q|stem|body)$/.test(name)) return 'prompt';
  if (/^(options|choices|answers|alternatives)$/.test(name)) return 'options';
  if (/^(key|why|hints?)$|answer|correct|expected|explan|solution|rationale|reason|rubric|feedback/.test(name)) return 'key';
  if (/^(kind|card|type|qtype|questiontype|format|language|lang|difficulty|level|targets?|claims|source|like|from|id|step|progress|where)$/.test(name)) return 'about';
  return 'other';
}

/** LaTeX commands a JSON string would read as an escape (`\frac` as a form feed and "rac"). */
const LATEX = /\\(?=(?:[^"\\/bfnrtu]|frac|forall|beta|bar|begin|binom|big|boxed|bmod|neq?|nabla|not|nu|right|rho|rangle|rceil|rfloor|rm|text|times|theta|tan|to|tfrac|triangle|tilde|underline|uparrow|upsilon)(?![a-z]{6}))/g;

function optionText(value) {
  if (value instanceof Num) return value.raw;
  if (typeof value === 'boolean') return String(value);
  if (typeof value === 'string') return value.trim();
  if (!(value instanceof Obj)) return '';
  // Its own text, not whether it's the right one.
  for (const wanted of ['text', 'label', 'option', 'content', 'value', 'choice']) {
    const found = value.members.find(([k, v]) => k.toLowerCase() === wanted && typeof v === 'string');
    if (found) return found[1].trim();
  }
  return '';
}

/** Options lettered, without the letter or the "I don't know" a model gives them itself. */
function lettered(values, out) {
  let options = values.map(optionText).filter(Boolean);
  const own = (o, i) => new RegExp(`^\\(?${String.fromCharCode(65 + (i % 26))}[.):] `, 'i').test(o);
  if (options.length > 1 && options.every(own)) options = options.map((o) => o.replace(/^\(?[a-z][.):] /i, '').trim());
  options.filter((o) => !/^i (don['’]t|do not) know\.?$/i.test(o)).forEach((o, i) => out.push(`${String.fromCharCode(65 + (i % 26))}. ${o}`));
}

/** `node` with the fields that fell into a list put back beside it: `"options": ["3", "4",
 * "answer": "B"` is options never closed, and the answer isn't one of them. */
function hoisted(node) {
  if (Array.isArray(node)) return node.map(hoisted);
  if (!(node instanceof Obj)) return node;
  const out = [];
  for (const [name, value] of node.members) {
    if (!Array.isArray(value) || value[0] instanceof Obj) {
      out.push([name, hoisted(value)]);
      continue;
    }
    out.push([name, value.filter((v) => !(v instanceof Obj)).map(hoisted)]);
    for (const v of value) if (v instanceof Obj) out.push(...v.members);
  }
  return new Obj(out);
}

function gatherWords(node, out) {
  if (Array.isArray(node)) {
    for (const item of node) {
      const found = out.length;
      gatherWords(item, out);
      if (out.length > found) return;
    }
  } else if (node instanceof Obj) {
    for (const wanted of ['prompt', 'other', 'options']) {
      for (const [name, value] of node.members) {
        if (questionField(name) !== wanted) continue;
        if (wanted === 'options' && (Array.isArray(value) || value instanceof Obj)) {
          lettered(Array.isArray(value) ? value : value.members.map(([, v]) => v), out);
        } else if (typeof value === 'string') {
          if (value.trim()) out.push(value.trim());
        } else gatherWords(value, out);
      }
    }
  }
}

/** A tutor's question block as words to read: the question and its options lettered, never its
 * answer, explanation or solution. Null when there's nothing to show. The Mac says the same
 * (`study::words` in trek-core; `fixtures/study-broken.json` holds both to it). */
export function questionWords(data) {
  const text = data.trim();
  const out = [];
  for (const form of [text.replace(/\\\\/g, '\u0001').replace(LATEX, '\\\\').replace(/\u0001/g, '\\\\'), text]) {
    gatherWords(hoisted(lenient(form).root), out);
    if (out.length) return out.join('\n\n');
  }
  // Plain words, up to where they give the answer.
  if (text.includes('{') || /^["'“[]/.test(text)) return null;
  const kept = [];
  for (const line of text.split('\n')) {
    const name = /^([^:=]{1,40})[:=]/.exec(line);
    if (name && questionField(name[1]) === 'key') break;
    kept.push(line);
  }
  return kept.join('\n').trim() || null;
}
