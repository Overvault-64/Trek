// What a computer says of a question a remote server asks before it does something (Google's do),
// and what the card takes: the iPhone app's `ServerForm` and `ServerAskWords`.

const KINDS = new Set(['text', 'number', 'yes_no', 'choice', 'several']);

/** "Gmail asks before “trash thread”". */
export const title = (form) => `${form.from} asks before “${form.label}”`;

/** What `row`'s server asks, or null. Half a question isn't put to anybody: every field is known here. */
export function asking(row) {
  const ask = row?.server;
  return ask?.request_id && ask.form?.from && (ask.form.fields || []).every((f) => KINDS.has(f.kind)) ? ask : null;
}

/** The row as the remote shows it: what's asked, without "Answer it on this Mac". */
export function tidied(row) {
  const ask = asking(row);
  return ask && row.needs?.kind === 'question' ? { ...row, needs: { ...row.needs, text: title(ask.form) } } : row;
}

/** The transcript as it's drawn: the waiting question's notice gives its place to the card, and one
 * that's over leaves the line that says what was picked. */
export function shown(items, ask) {
  const over = / asked before .+ on this (Mac|PC|computer)\.$/;
  const stays = (i) => i.kind !== 'notice' || typeof i.text !== 'string' || !(over.test(i.text) || (ask && i.text.startsWith(`${title(ask.form)}. Answer it on this `)));
  return items.every(stays) ? items : items.filter(stays);
}

/** The one pick that is the whole question, as a row of buttons, or null. */
export function buttons(form) {
  const [only, ...more] = form.fields || [];
  return only?.kind === 'choice' && !more.length && only.choices.length <= 8 ? only : null;
}

/** Whether any choice, or any yes, is kept at the server. */
export const lasts = (form) => (form.fields || []).some((f) => f.lasting || (f.choices || []).some((c) => c.lasting));

/** Whether `given` picks anything the server would keep for later. */
export function picksLasting(form, given) {
  return (form.fields || []).some((f) => (f.lasting && given?.[f.key] === true) || (f.choices || []).some((c) => c.lasting && [given?.[f.key]].flat().includes(c.value)));
}

/** A card that has only just come up takes no click yet: it may have come up under one meant for
 * what was there before, such as the first of two questions. (The computer's `CLICK_GUARD`.) */
export const CLICK_GUARD = 400;
export const takesClicks = (up, now) => now - up >= CLICK_GUARD;

/** What's filled in to begin with: the server's suggestions, but never a choice it would keep. */
export function suggested(form) {
  const out = {};
  for (const f of buttons(form) ? [] : form.fields || []) {
    if (f.default != null && !f.lasting && !picksLasting(form, { [f.key]: f.default })) out[f.key] = f.default;
  }
  return out;
}

const empty = (v) => v == null || (typeof v === 'string' && !v.trim()) || (Array.isArray(v) && !v.length);

/** Nothing that's needed is missing. What a field takes, the computer checks. */
export const complete = (form, given) => (form.fields || []).every((f) => !f.required || !empty(given[f.key]));

/** `given` as it goes: only what was asked for, nothing empty, a number as a number. */
export function answer(form, given) {
  const out = {};
  for (const f of form.fields || []) {
    const v = given[f.key];
    if (empty(v)) continue;
    const n = f.kind === 'number' && typeof v === 'string' ? Number(v.trim()) : NaN;
    out[f.key] = Number.isFinite(n) ? n : v;
  }
  return out;
}
