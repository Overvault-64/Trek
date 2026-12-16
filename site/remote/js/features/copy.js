// Copying from an answer's cards, with a word on how it went.

import * as app from '../model.js';

export async function copyText(text, done) {
  try {
    await navigator.clipboard.writeText(text);
    app.toast(done);
  } catch {
    app.toast('Couldn’t copy', 'negative');
  }
}
