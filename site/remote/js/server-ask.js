// A remote server asks before it does something (the iPhone app's `ServerAskCard`): who asks, its
// message as its own plain words, and exactly the choices or fields that came. The answer is the
// person's, sent once to the computer, which checks it.

import { useLayoutEffect, useRef, useState } from '../vendor/hooks.mjs';
import { html, Icon } from './ui.js';
import * as app from './model.js';
import { refusal } from './secret-words.js';
import { answer, buttons, complete, lasts, picksLasting, suggested, takesClicks, title } from './server-words.js';

const INPUTS = { email: 'email', uri: 'url', date: 'date' };

export function ServerCard({ row, ask }) {
  const state = app.useApp();
  const { form } = ask;
  const [given, setGiven] = useState(() => suggested(form));
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const [up] = useState(() => performance.now());
  const machine = state.machine?.name || 'your computer';
  const off = busy || state.status !== 'online';
  const pick = buttons(form);

  const send = async (values) => {
    if (!takesClicks(up, performance.now())) return;
    if (values && picksLasting(form, values) && !confirm(`Let ${form.from} do this without asking again? It keeps that itself.`)) return;
    setBusy(true);
    setNote('');
    try {
      await app.ask({ type: 'answer', thread_id: row.id, request_id: ask.request_id, response: values ? { kind: 'server', answer: values } : { kind: 'server' } });
    } catch (err) {
      setBusy(false);
      if (err?.code === 'conflict' || err?.code === 'not_found') app.toast(`${form.from}’s question was already answered.`);
      else setNote(refusal(err?.message, machine));
    }
  };
  const set = (key, value) => {
    setGiven((now) => ({ ...now, [key]: value }));
    setNote('');
  };
  const button = (c, main) =>
    html`<button key=${c.value} class=${`btn ${main ? 'primary' : ''}`} type="button" disabled=${off || (c.lasting && !ask.lasting)} onClick=${() => send({ [pick.key]: c.value })}>${c.title}</button>`;
  const cancel = html`<button class="btn" type="button" disabled=${off} onClick=${() => send(null)}>Cancel</button>`;

  // Its no first, what the server would keep, and the yes for this once last, as the computer has them.
  const noes = pick ? pick.choices.filter((c) => c.no) : [];
  const main = noes.length ? pick.choices.find((c) => !c.no && !c.lasting) : null;
  return html`<div class="card ask server">
    <div class="card-head"><${Icon} name="shield" size="s" /><span class="grow" title=${form.tool}>${title(form)}</span></div>
    ${form.account && html`<p class="muted">${form.account}</p>`}
    ${form.again && html`<p class="muted">${form.from} asks again: what it asked before ran out, or it has more to ask.</p>`}
    ${form.message && html`<${Message} text=${form.message} />`}
    ${(form.fields || []).map(
      (f) => html`<div class="server-field" key=${f.key}>
        <div class="server-name" id=${`${ask.request_id}-${f.key}`}>${f.title}${!f.required && !pick ? ' (optional)' : ''}</div>
        ${f.about && html`<p class="muted">${f.about}</p>`}
        ${!pick && html`<${Takes} field=${f} id=${`${ask.request_id}-${f.key}`} value=${given[f.key]} lasting=${ask.lasting} disabled=${busy} set=${(v) => set(f.key, v)} />`}
      </div>`,
    )}
    ${(note || state.status !== 'online') && html`<p class="secret-note" role="status">${note || `${machine} isn’t connected. Answer once it’s back.`}</p>`}
    <div class="row-btns">
      ${pick
        ? html`${noes.length ? noes.map((c) => button(c)) : cancel} ${pick.choices.filter((c) => !c.no && c !== main).map((c) => button(c))} ${main && button(main, true)}`
        : html`${cancel}<button class="btn primary" type="button" disabled=${off || !complete(form, given)} onClick=${() => send(answer(form, given))}>${form.fields?.length ? 'Answer' : 'Continue'}</button>`}
    </div>
    ${lasts(form) && html`<p class="muted server-kept">An “always” choice is kept at ${form.from}, not in Trek.${ask.lasting ? '' : ` It’s made on ${machine}.`}</p>`}
  </div>`;
}

/** The server's words, and that there's more of them than the box shows. */
function Message({ text }) {
  const box = useRef(null);
  const [more, setMore] = useState(false);
  useLayoutEffect(() => {
    const look = () => setMore(box.current.scrollHeight > box.current.clientHeight + 1);
    look();
    const watch = new ResizeObserver(look);
    watch.observe(box.current);
    return () => watch.disconnect();
  }, [text]);
  return html`<pre class="detail" ref=${box}>${text}</pre>
    ${more && html`<p class="muted server-more">There’s more: scroll to read it all</p>`}`;
}

function Takes({ field: f, id, value, lasting, disabled, set }) {
  if (f.kind === 'text' || f.kind === 'number') {
    return html`<input class="input" type=${INPUTS[f.format] || 'text'} inputmode=${f.kind === 'number' ? 'decimal' : undefined} autocomplete="off" aria-labelledby=${id} value=${value ?? ''} disabled=${disabled} onInput=${(e) => set(e.target.value)} />`;
  }
  const several = f.kind === 'several';
  const choices = f.kind === 'yes_no' ? [{ value: true, title: 'Yes', lasting: f.lasting }, { value: false, title: 'No' }] : f.choices;
  const has = (v) => (several ? (value || []).includes(v) : value === v);
  const toggle = (v) => set(!several ? v : has(v) ? value.filter((x) => x !== v) : [...(value || []), v]);
  return html`<div role="group" aria-labelledby=${id}>
    ${choices.map(
      (c) => html`<button key=${String(c.value)} type="button" class="option" aria-pressed=${has(c.value) ? 'true' : 'false'} disabled=${disabled || (c.lasting && !lasting)} onClick=${() => toggle(c.value)}>
        <${Icon} name=${has(c.value) ? 'check' : several ? 'plus' : 'forward'} size="s" /><span class="label">${c.title}</span>
      </button>`,
    )}
  </div>`;
}
