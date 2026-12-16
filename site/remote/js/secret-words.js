// What a computer says about a secret's request, for devices that couldn't answer it, as the remote
// says it (the iPhone app's `SecretWords`): here "this Mac" is somewhere else, and the card takes it.

/** The first Trek that takes one from a paired device. */
export const SINCE = '0.4.68';
/** How long something typed waits in a page that isn't on screen: time to go and copy the rest. */
export const KEPT_AWAY = 120_000;
/** Said when a message would go while `ask` waits: where the card can't take it there's nothing to choose. */
export function held(ask, agent) {
  return answerable(ask)
    ? 'The secret goes in the card, not the chat. Choose “Don’t give it” to say something else.'
    : `${agent || 'The agent'} is waiting for ${ask.name}, so no message can go yet. Stop the turn to say something else.`;
}

/** Whether `ask` came with a request to answer (Trek 0.4.68 or later). */
export function answerable(ask) {
  return !!ask?.request_id;
}

/** The variable name between `start` and `end`, if that's how `text` reads. */
function between(text, start, end) {
  if (typeof text !== 'string' || !text.startsWith(start)) return null;
  const at = text.indexOf(end, start.length);
  const name = at < 0 ? '' : text.slice(start.length, at);
  return /^\w+$/.test(name) ? name : null;
}
const asked = (text) => between(text, 'Needs ', '. Enter it on ');
const closed = (text) => between(text, 'Asked for ', ' on this ');
const saved = (text) => between(text, '', ' saved for this session. ');

/**
 * The notice in `batch` that a closed request was given, for a request never seen here: it was asked
 * and answered while this page was away, and such a batch has the notices before the requests they
 * answer. The computer numbers the two together, the request last, so it's the newest one numbered
 * below; one notice answers one request (`taken`, a Set of ids).
 */
export function noticeFor(request, batch, taken) {
  const name = request.kind === 'notice' ? closed(request.text) : null;
  if (!name) return null;
  let found = null;
  for (const item of batch) {
    if (item.kind !== 'notice' || saved(item.text) !== name || !(item.seq < request.seq) || taken.has(item.id)) continue;
    if (!found || item.seq > found.seq) found = item;
  }
  if (found) taken.add(found.id);
  return found?.id ?? null;
}

/**
 * A thread's row as the remote shows it: what it needs, never "on this Mac", which is somewhere else
 * from here. A Trek before 0.4.68 sends no request to answer, but says the name.
 */
export function tidied(row) {
  const name = row?.needs ? asked(row.needs.text) : null;
  if (!name) return row;
  return { ...row, needs: { ...row.needs, text: `Needs ${name}` }, secret: row.secret || { request_id: '', name, why: '' } };
}

/**
 * The transcript as it's drawn: the notice of the request that's waiting gives its place to the card,
 * and one that's over is a single line, "GITHUB_TOKEN given" or "not given".
 */
export function shown(items, waiting) {
  const notice = (i) => i.kind === 'notice' && typeof i.text === 'string';
  if (!items.some((i) => notice(i) && (asked(i.text) || closed(i.text) || saved(i.text)))) return items;
  const out = [];
  const given = new Map(); // names given by a notice further down, not yet matched to their request
  for (const item of [...items].reverse()) {
    const was = notice(item) ? saved(item.text) : null;
    const over = notice(item) ? closed(item.text) : null;
    const needs = notice(item) ? asked(item.text) : null;
    if (was) {
      given.set(was, (given.get(was) || 0) + 1);
      out.push({ ...item, text: `${was} given` });
    } else if (over || needs) {
      const n = given.get(over || needs) || 0;
      if (n) given.set(over || needs, n - 1);
      else if (over) out.push({ ...item, text: `${over} not given` });
      else if (waiting?.name !== needs) out.push({ ...item, text: `Needs ${needs}` });
    } else {
      out.push(item);
    }
  }
  return out.reverse();
}

/** What `row`'s agent waits for, or null. */
export function waiting(row) {
  return row?.secret?.name ? row.secret : null;
}

/** A refusal in words that are right from here: "this Mac" is the computer that said it. */
export function refusal(message, name) {
  return String(message || 'It didn’t go. Try again.').replace(/\bthis (Mac|PC|computer)\b/g, () => name);
}
