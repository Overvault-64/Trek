// Added by Trek: a script an extension registers has to name sites, as in Chrome (WebKit takes
// other addresses in `matches` too). It goes before anything of the
// extension's own: in its worker with the shim, in its pages from Trek (webkit.rs, `guard`).
(() => {
  const api = globalThis.chrome && globalThis.chrome.scripting;
  if (!api) return;
  // Kept from here on: what the extension makes of these later doesn't matter. Nor what it adds
  // to `Object.prototype` and `Array.prototype`: only a list's own entries are read, by index.
  const { apply, defineProperty, getOwnPropertyDescriptor, getPrototypeOf } = Reflect;
  const { parse, stringify } = JSON;
  const { isArray } = Array;
  const { freeze } = Object;
  const { toLowerCase, includes } = String.prototype;
  const Refused = TypeError;
  const refuse = Promise.reject.bind(Promise);
  const top = Object.prototype;
  // WebKit makes the object again once nothing holds it, without what's added here.
  try { defineProperty(globalThis, Symbol('trek'), { value: api, enumerable: false, writable: false, configurable: false }); } catch {}
  // Whether `matches` (a list with nothing behind it that answers differently the next time) is
  // of sites alone.
  const ofSites = (matches) => {
    if (!isArray(matches)) return false;
    for (let i = 0; i < matches.length; i++) {
      const site = matches[i];
      if (typeof site !== 'string' || apply(includes, apply(toLowerCase, site, []), ['-extension:'])) return false;
    }
    return true;
  };
  // Shuts what was looked at: WebKit reads it next, running what the extension added to
  // `Object.prototype` as it does (a getter, `toJSON`), which finds nothing to change or answer.
  // (With no prototype at all WebKit leaves a script out without a word.)
  const nothing = { __proto__: null, value: undefined, enumerable: false, writable: false, configurable: false };
  const shut = (object, ...names) => {
    for (let i = 0; i < names.length; i++) defineProperty(object, names[i], nothing);
    defineProperty(object, 'toJSON', nothing);
    freeze(object);
  };
  // What it's asked to register, read once: the copy that's looked at is the one that's used.
  const sites = (scripts) => {
    const text = stringify(scripts);
    const copy = typeof text === 'string' ? parse(text) : null;
    if (!isArray(copy)) return null;
    for (let i = 0; i < copy.length; i++) {
      const script = copy[i];
      if (!script || typeof script !== 'object' || isArray(script)) return null;
      const own = getOwnPropertyDescriptor(script, 'matches');
      if (own) {
        if (!ofSites(own.value)) return null;
        shut(own.value);
        shut(script);
      } else {
        shut(script, 'matches');
      }
    }
    shut(copy);
    return copy;
  };
  // One that WebKit kept from before (it does so even once the extension is taken out) goes. Not
  // asked from a frame: WebKit ends a site's page whose process asks for an extension's scripts.
  const framed = typeof window !== 'undefined' && window !== window.top;
  if (!framed && typeof api.getRegisteredContentScripts === 'function' && typeof api.unregisterContentScripts === 'function') {
    const drop = api.unregisterContentScripts.bind(api);
    Promise.resolve(api.getRegisteredContentScripts()).then((kept) => {
      for (let i = 0; i < kept.length; i++) {
        const { id, matches } = kept[i];
        if (!ofSites(matches)) drop({ ids: [id] });
      }
    }).catch(() => {});
  }
  for (const name of ['registerContentScripts', 'updateContentScripts']) {
    const real = api[name];
    if (typeof real !== 'function') continue;
    const guarded = {
      [name](scripts, done) {
        const copy = sites(scripts);
        if (!copy) return refuse(new Refused(`Invalid call to scripting.${name}(). 'matches' isn't a list of sites.`));
        return apply(real, api, typeof done === 'function' ? [copy, done] : [copy]);
      },
    }[name];
    for (let at = api; at && at !== top; at = getPrototypeOf(at)) {
      if (at !== api && !getOwnPropertyDescriptor(at, name)) continue;
      try { defineProperty(at, name, { value: guarded, enumerable: true, writable: false, configurable: false }); } catch {}
    }
  }
})();
