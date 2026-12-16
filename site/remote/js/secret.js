// A secret an agent asks for (`request_secret`): its card, pinned over the composer as every request
// is (the iPhone app's `SecretCard`). What's typed stays in the card's own state: never in a draft,
// the page's storage or a log. It goes once, over the connection pinned to that computer's
// certificate, and is cleared when it's sent, when the card goes, and when the page has been left
// for a while.

import { useEffect, useRef, useState } from '../vendor/hooks.mjs';
import { html, Icon } from './ui.js';
import * as app from './model.js';
import { KEPT_AWAY, SINCE, answerable, refusal, waiting } from './secret-words.js';

export function SecretCard({ row, ask }) {
  const state = app.useApp();
  const [value, setValue] = useState('');
  const [open, setOpen] = useState(false);
  const [phase, setPhase] = useState('typing'); // typing, sending, given, declined
  const [note, setNote] = useState('');
  const pasted = useRef(null); // what the Paste button brought, to take it off the clipboard after
  const left = useRef(0);
  const holds = useRef(false);
  const cleared = useRef(0); // bumped each time: a paste still being read then is let go
  holds.current = !!value && phase === 'typing';

  const machine = state.machine?.name || 'your computer';
  const online = state.status === 'online';
  const served = answerable(ask) && app.has('secret_answer');
  const lines = value.trim() ? value.trim().split(/\r\n|\r|\n/).length : 0;

  const clear = () => {
    setValue('');
    setOpen(false);
    pasted.current = null;
    cleared.current += 1;
  };

  // Out of sight: hidden at once, and cleared when it stays away. A page that's frozen meanwhile
  // has it cleared as it comes back, before it's drawn with it.
  useEffect(() => {
    let timer = null;
    const drop = () => {
      if (holds.current) setNote('What you typed was cleared while you were away.');
      clear();
    };
    const turn = () => {
      clearTimeout(timer);
      if (document.visibilityState === 'hidden') {
        setOpen(false);
        left.current = Date.now();
        timer = setTimeout(drop, KEPT_AWAY);
      } else if (left.current && Date.now() - left.current >= KEPT_AWAY) {
        drop();
      }
    };
    document.addEventListener('visibilitychange', turn);
    window.addEventListener('pagehide', clear);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', turn);
      window.removeEventListener('pagehide', clear);
    };
  }, []);

  // Answered on the computer, or the turn ended, with something typed here: said once, as it goes.
  useEffect(
    () => () => {
      if (holds.current && waiting(app.row(row.id))?.request_id !== ask.request_id) app.toast(`${ask.name} isn’t needed any more. What you typed is gone from here.`);
    },
    [],
  );

  const type = (text) => {
    setValue(text);
    setNote('');
  };

  const paste = async () => {
    const at = cleared.current;
    try {
      const text = await navigator.clipboard.readText();
      if (cleared.current !== at) return undefined;
      if (!text.trim()) return setNote('There’s nothing copied to paste.');
      pasted.current = text;
      type(text);
    } catch {
      setNote('The browser didn’t let Trek paste. Press and hold the field to paste.');
    }
  };
  // A field of one line drops a key's line breaks; what was copied is taken whole.
  const onPaste = (e) => {
    const text = e.clipboardData?.getData('text') || '';
    if (!/[\r\n]/.test(text.trim())) return;
    e.preventDefault();
    type(text);
  };

  const answer = async (secret) => {
    const copied = pasted.current;
    setPhase('sending');
    setNote('');
    // Typed into a message box first, as it was: it mustn't go from there later by accident.
    if (secret != null) window.dispatchEvent(new CustomEvent('trek-secret-sent', { detail: secret }));
    try {
      const response = secret == null ? { kind: 'secret' } : { kind: 'secret', value: secret };
      await app.ask({ type: 'answer', thread_id: row.id, request_id: ask.request_id, response });
      clear();
      setPhase(secret == null ? 'declined' : 'given');
      if (secret != null && copied != null) {
        // Only if it's still what was pasted: something copied since is the user's.
        if ((await navigator.clipboard.readText()) === copied) await navigator.clipboard.writeText('');
      }
    } catch (err) {
      if (err?.code === 'conflict' || err?.code === 'not_found') {
        clear();
        app.toast(`${ask.name} was already answered.`);
      }
      if (err?.code === 'host_error') {
        // It couldn't be saved there, and the request is over: said here, as the card goes.
        clear();
        app.toast(refusal(err.message, machine), 'negative');
      }
      setPhase((now) => (now === 'sending' ? 'typing' : now));
      setNote(refusal(err?.message, machine));
    }
  };
  const send = () => {
    if (value.trim() && online && phase === 'typing') answer(value.trim());
  };

  if (phase === 'given' || phase === 'declined') {
    return html`<div class="notice" role="status">${ask.name} ${phase === 'given' ? 'given' : 'not given'}</div>`;
  }
  const sending = phase === 'sending';
  const stop = () => app.ask({ type: 'interrupt', thread_id: row.id }).catch((err) => app.toast(refusal(err.message, machine), 'negative'));
  return html`<div class="card ask secret">
    <div class="card-head"><${Icon} name="key" size="s" /><span class="grow">${row.agent?.name || 'The agent'} needs a secret</span></div>
    <div class="secret-name mono">${ask.name}</div>
    ${ask.why && html`<p class="muted">${ask.why}</p>`}
    ${!served
      ? html`<p class="muted">${machine} needs Trek ${SINCE} or later to take it from here.</p>
          <div class="row-btns"><button class="btn" type="button" disabled=${!online} onClick=${stop}>Stop the turn</button></div>`
      : html`<div class="secret-field">
            ${lines > 1
              ? html`<div class="input muted">${lines} lines, hidden</div>`
              : html`<input
                  class="input"
                  type="password"
                  autocomplete="off"
                  autocapitalize="off"
                  autocorrect="off"
                  spellcheck="false"
                  enterkeyhint="send"
                  placeholder="Type or paste it"
                  aria-label=${ask.name}
                  value=${value}
                  disabled=${sending}
                  onInput=${(e) => type(e.target.value)}
                  onPaste=${onPaste}
                  onKeyDown=${(e) => {
                    if (e.key === 'Enter' && !e.isComposing) {
                      e.preventDefault();
                      send();
                    }
                  }}
                />`}
            ${!value && navigator.clipboard?.readText && html`<button class="btn" type="button" disabled=${sending} onClick=${paste}>Paste</button>`}
            ${value && html`<button class="icon-btn" type="button" aria-label=${open ? 'Hide what you typed' : 'Show what you typed'} aria-pressed=${open ? 'true' : 'false'} disabled=${sending} onClick=${() => setOpen(!open)}><${Icon} name=${open ? 'eyeOff' : 'eye'} /></button>`}
            ${value && html`<button class="icon-btn" type="button" aria-label="Clear" disabled=${sending} onClick=${clear}><${Icon} name="x" /></button>`}
          </div>
          ${open && value && html`<pre class="detail secret-shown" aria-hidden="true">${value.trim()}</pre>`}
          <p class=${note && online ? 'secret-note' : 'muted'} role=${note ? 'status' : undefined}>
            ${!online ? `${machine} isn’t connected. Send it once it’s back.` : note || `Goes encrypted to ${machine}, into a private file for this session. It stays out of the conversation.`}
          </p>
          <div class="row-btns">
            <button class="btn" type="button" disabled=${sending || !online} onClick=${() => answer(null)}>Don’t give it</button>
            <button class="btn primary" type="button" disabled=${!value.trim() || sending || !online} onClick=${send}>${sending ? 'Sending…' : 'Send'}</button>
          </div>`}
  </div>`;
}
