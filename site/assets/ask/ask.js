/* trekdesktop.com: everything the page does with script. All of it is extra: without this file the
   page reads the same, the download keys still switch (they are radio buttons), and every link
   still goes to the latest release.

   1. The download card: picks the visitor's system, keeps every card on the page on the same key,
      slides the thumb, copies commands, points each file at the latest release once GitHub's API
      answers (version and sizes come from there, never from the page), and on a phone offers to
      send the page to a computer. Saying yes to it clears the Inbox: "You said yes".
   3. Optional transitions respect reduced motion. */
(() => {
  "use strict";
  const root = document.documentElement;
  const all = (s, el = document) => Array.from(el.querySelectorAll(s));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const OUT = "cubic-bezier(0.16, 1, 0.3, 1)";
  // Something that travels and should be followed by eye: a gentle start, a long settle, no bounce.
  const GLIDE = "cubic-bezier(0.3, 0, 0, 1)";

  /* ---- 1. the download card ---- */
  const REPO = "dokyit/Trek";
  const LATEST = `https://github.com/${REPO}/releases/latest`;
  const API = `https://api.github.com/repos/${REPO}/releases/latest`;
  const DOWNLOADS = `https://github.com/${REPO}/releases/download/`;
  const BUILDS = {
    "mac-arm": /^Trek-[\w.+-]+-darwin-aarch64\.dmg$/,
    "mac-intel": /^Trek-[\w.+-]+-darwin-x86_64\.dmg$/,
    "win-setup": /^Trek-Setup-x86_64\.exe$/,
    "win-zip": /^Trek-[\w.+-]+-windows-x86_64\.zip$/,
    "linux-appimage": /^Trek-[\w.+-]+-linux-x86_64\.AppImage$/,
    "linux-arm": /^Trek-[\w.+-]+-linux-aarch64\.AppImage$/,
    "linux-deb": /^trek_[\w.+~-]+_amd64\.deb$/,
    "linux-deb-arm": /^trek_[\w.+~-]+_arm64\.deb$/,
    "linux-rpm": /^trek-[\w.+~-]+\.x86_64\.rpm$/i,
  };
  const FALLBACK = { "win-setup": `${LATEST}/download/Trek-Setup-x86_64.exe` };
  const mb = (b) => `${Math.round(b / 1e6)} MB`;

  function chipFromGpu() {
    try {
      const gl = document.createElement("canvas").getContext("webgl");
      if (!gl) return null;
      const info = gl.getExtension("WEBGL_debug_renderer_info");
      const name = String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) || "");
      if (/Apple M\d/i.test(name)) return "mac-arm";
      if (/Intel|AMD|Radeon|NVIDIA|GeForce/i.test(name)) return "mac-intel";
    } catch (_) { /* undecided */ }
    return null;
  }

  async function detect() {
    const forced = (new URLSearchParams(location.search).get("os") || "").toLowerCase();
    if (forced.startsWith("win")) return { key: "win", build: "win-setup" };
    if (forced === "linux") return { key: "linux", build: "linux-appimage" };
    if (forced.startsWith("mac")) return { key: "mac", build: "mac-arm" };
    if (forced === "cli") return { key: "cli", build: null };
    const ua = navigator.userAgent || "";
    const data = navigator.userAgentData;
    const platform = (data && data.platform) || navigator.platform || "";
    const touchMac = /Mac/i.test(platform) && navigator.maxTouchPoints > 1;
    if ((data && data.mobile) || /iPhone|iPad|iPod|Android/i.test(ua) || touchMac) return { key: "mac", build: null, mobile: true };
    if (/Win/i.test(platform) || /Windows/i.test(ua)) return { key: "win", build: "win-setup" };
    if (/Mac/i.test(platform) || /Macintosh/i.test(ua)) {
      let build = null;
      if (data && data.getHighEntropyValues) {
        try {
          const { architecture } = await data.getHighEntropyValues(["architecture"]);
          if (architecture === "arm") build = "mac-arm"; else if (architecture === "x86") build = "mac-intel";
        } catch (_) { /* refused */ }
      }
      return { key: "mac", build: build || chipFromGpu() || "mac-arm" };
    }
    if (/Linux|X11|CrOS/i.test(`${platform} ${ua}`)) {
      const arm = /aarch64|arm64|armv8/i.test(`${platform} ${ua}`);
      return { key: "linux", build: arm ? "linux-arm" : "linux-appimage" };
    }
    return { key: "mac", build: null };
  }

  async function latest() {
    const stop = new AbortController();
    const timer = setTimeout(() => stop.abort(), 6000);
    try {
      const r = await fetch(API, { headers: { Accept: "application/vnd.github+json" }, signal: stop.signal });
      if (!r.ok) return null;
      const rel = await r.json();
      if (!rel || rel.draft || rel.prerelease || !Array.isArray(rel.assets)) return null;
      const assets = {};
      for (const a of rel.assets) {
        const url = String(a.browser_download_url || "");
        if (!url.startsWith(DOWNLOADS)) continue;
        for (const [k, re] of Object.entries(BUILDS)) if (re.test(String(a.name))) assets[k] = { url, size: Number(a.size) || 0 };
      }
      return { assets };
    } catch (_) { return null; } finally { clearTimeout(timer); }
  }

  // An Intel Mac or an Arm Linux visitor gets their own build on the main button.
  function swapFor(build) {
    for (const pane of all(".get-pane")) {
      const main = pane.querySelector("[data-primary]");
      const alt = pane.querySelector("[data-alt]");
      const chip = pane.querySelector("[data-chip]");
      if (!main || !alt || !chip || alt.dataset.build !== build) continue;
      alt.dataset.build = main.dataset.build;
      main.dataset.build = build;
      chip.textContent = chip.dataset.b;
      alt.querySelector("[data-alt-label]").textContent = alt.dataset.labelB;
    }
  }

  function paint(rel) {
    const assets = (rel && rel.assets) || {};
    const href = (k) => (assets[k] && assets[k].url) || FALLBACK[k] || LATEST;
    for (const a of all("[data-build]")) {
      const k = a.dataset.build;
      a.href = href(k);
      if (a.hasAttribute("data-primary")) {
        const s = a.closest(".get-pane").querySelector("[data-size]");
        if (s) s.textContent = assets[k] && assets[k].size ? `· ${mb(assets[k].size)}` : "";
      }
      if (a.hasAttribute("data-optional")) a.hidden = !assets[k];
    }
  }

  const sets = all("[data-get]");
  function thumb(set) {
    const strip = set.querySelector(".get-os");
    const on = strip && strip.querySelector("input:checked");
    if (!on) return;
    const key = on.closest(".os-k");
    strip.style.setProperty("--tx", `${key.offsetLeft}px`);
    strip.style.setProperty("--tw", `${key.offsetWidth}px`);
  }
  function choose(key) {
    for (const set of sets) {
      const r = set.querySelector(`.get-os input[value="${key}"]`);
      if (r && !r.checked) r.checked = true;
      thumb(set);
    }
    root.dataset.os = key;
  }

  // Saying yes: a download, a copied command or a sent link clears the one thing that waited.
  function yes() {
    for (const el of all("[data-wait]")) el.textContent = "Ready to install";
    for (const el of all(".ask-card")) el.classList.add("is-done");
    for (const el of all("[data-inbox-n]")) el.textContent = "0";
  }

  for (const set of sets) {
    set.classList.add("is-live");
    set.addEventListener("change", (e) => { if (e.target.matches(".get-os input")) choose(e.target.value); });
    const said = set.querySelector("[data-copied]");
    set.addEventListener("click", async (e) => {
      if (e.target.closest("a[data-build]")) { yes(); return; }
      const b = e.target.closest(".copy");
      if (!b) return;
      try {
        await navigator.clipboard.writeText(b.dataset.copy);
        b.classList.add("is-done");
        if (said) said.textContent = "Copied";
        yes();
        setTimeout(() => { b.classList.remove("is-done"); if (said) said.textContent = ""; }, 1600);
      } catch (_) {
        if (said) said.textContent = "Couldn’t copy. Select the text instead.";
      }
    });
    thumb(set);
  }
  // On a phone nothing here can be installed: the main action sends the page to where it can.
  function phone() {
    for (const set of sets) {
      const b = set.querySelector("[data-share]");
      if (!b) continue;
      set.classList.add("is-phone");
      b.hidden = false;
      const said = set.querySelector("[data-copied]");
      b.addEventListener("click", async () => {
        const url = location.origin + location.pathname;
        try {
          if (navigator.share) { await navigator.share({ title: document.title, url }); yes(); }
          else { await navigator.clipboard.writeText(url); b.querySelector("span").textContent = "Link copied"; if (said) said.textContent = "Link copied"; yes(); }
        } catch (_) { /* closed without sharing */ }
      });
    }
  }
  addEventListener("resize", () => sets.forEach(thumb));
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => sets.forEach(thumb));

  detect().then((who) => {
    if (who.build === "mac-intel" || who.build === "linux-arm") swapFor(who.build);
    choose(who.key);
    for (const set of sets) set.classList.add("is-set");
    if (who.mobile) phone();
    paint(null);
    latest().then((rel) => { if (rel) paint(rel); });
  });

  // A local, scripted version of the two example threads in the product captures.
  for (const desk of all("[data-workspace]")) {
    const find = selector => desk.querySelector(selector);
    const run = find("[data-run]");
    const note = find("[data-note]");
    const change = find("[data-diff]");
    const patches = all(".patch", desk);
    const edits = find("[data-edit]");
    const review = find("[data-review]");
    const originals = [edits, review].map(el => el.innerHTML);
    const pause = ms => calm ? Promise.resolve() : new Promise(resolve => setTimeout(resolve, ms));
    change.addEventListener("click", () => {
      patches[1].open = true;
      patches[1].querySelector("summary").focus({ preventScroll: true });
      patches[1].scrollIntoView({ block: "center", behavior: calm ? "instant" : "smooth" });
    });
    run.addEventListener("click", async () => {
      if (run.getAttribute("aria-disabled") === "true") return;
      run.setAttribute("aria-disabled", "true");
      run.textContent = "Working…";
      change.hidden = true;
      for (const patch of patches) patch.hidden = true;
      note.textContent = "Two threads running";
      find("[data-incoming]").textContent = "No questions";
      edits.textContent = "Reading the argument parser in cli.rs…";
      review.textContent = "Checking how the CLI writes output…";
      await pause(950);
      edits.textContent = "Adding --verbose to Config…";
      review.textContent = "Reading the sync command…";
      await pause(1000);
      edits.innerHTML = originals[0];
      patches[0].hidden = false;
      patches[0].open = true;
      note.textContent = "Claude Code finished. Reviewing…";
      await pause(950);
      review.innerHTML = originals[1];
      patches[1].hidden = false;
      patches[1].open = false;
      find("[data-incoming]").textContent = "Review the verbose flag";
      note.textContent = "One suggestion in sync.rs";
      change.hidden = false;
      run.textContent = "Replay example ↻";
      run.removeAttribute("aria-disabled");
    });
  }

  for (const panel of all("[data-panel]")) {
    const feedback = panel.querySelector(".feedback");
    const result = panel.querySelector("[data-result]");
    function show(title, message) {
      result.querySelector("strong").textContent = title;
      result.querySelector("span").textContent = message;
      result.hidden = false;
    }
    panel.addEventListener("click", event => {
      const button = event.target.closest("button");
      if (!button) return;
      const data = button.dataset;
      if ("place" in data || "answer" in data) {
        for (const choice of all("button", panel)) choice.setAttribute("aria-pressed", String(choice === button));
      }
      if ("place" in data) {
        const separate = data.place !== "Local";
        feedback.textContent = separate ? "New branch from main" : "Current folder · main";
        show(separate ? "trek/fix-the-login-redirect" : "main", separate ? "This thread gets a separate checkout." : "Edits go into the project folder.");
      } else if ("answer" in data) {
        feedback.textContent = "Answered · Inbox clear";
        show("Claude Code", "I’ll send verbose logs to " + data.answer + ".");
      } else if ("pick" in data) {
        const picked = button.getAttribute("aria-pressed") !== "true";
        button.setAttribute("aria-pressed", String(picked));
        if (picked) show("Attached to chat", '<button>Subscribe</button>');
        else result.hidden = true;
        feedback.textContent = picked ? "Pick again to remove the element." : "Pick the Subscribe button to attach it to the chat.";
      } else if ("access" in data) {
        const on = button.getAttribute("aria-checked") !== "true";
        button.setAttribute("aria-checked", String(on));
        button.textContent = on ? "On" : "Off";
        if (on) show("Mac permissions", "Allow Accessibility to click and type in the chosen window.");
        else result.hidden = true;
      } else if ("consult" in data) {
        const expanded = button.getAttribute("aria-expanded") !== "true";
        button.setAttribute("aria-expanded", String(expanded));
        if (expanded) show("Codex · Advice", "Keep stdout clean for scripts. Write verbose logs to stderr and test both streams.");
        else result.hidden = true;
        button.lastChild.textContent = expanded ? " Hide advice" : " Consult Codex";
      }
    });
  }

  /* ---- 3. the page ---- */
  // A change of system theme repaints at once: nothing fades through a mix of both. Turning
  // transitions off also cuts short any that the change has already started.
  let retheme = 0;
  dark.addEventListener("change", () => {
    root.classList.add("is-retheme");
    clearTimeout(retheme);
    retheme = setTimeout(() => root.classList.remove("is-retheme"), 200);
  });
  // Rise on scroll. Brothers arrive one after the other.
  if (!calm && "IntersectionObserver" in window) {
    const seen = new Map();
    for (const el of all("[data-rise]")) {
      const p = el.parentElement;
      const i = seen.get(p) || 0;
      el.style.setProperty("--i", String(Math.min(i, 5)));
      seen.set(p, i + 1);
    }
    const io = new IntersectionObserver((es) => {
      for (const e of es) if (e.isIntersecting) { e.target.classList.add("is-in"); io.unobserve(e.target); }
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    for (const ul of all("[data-names]")) all("li", ul).forEach((li, n) => li.style.setProperty("--n", String(n)));
    root.classList.add("is-armed");
    for (const el of all("[data-rise], .q")) io.observe(el);
  }

  // The closing answer arrives word by word when it is reached.
  const last = document.querySelector(".close-h");
  if (last && !calm && last.animate && "IntersectionObserver" in window) {
    // Its lines are already spans; each rises in turn.
    const ws = all(".w", last);
    for (const w of ws) w.style.opacity = "0";
    new IntersectionObserver((es, io) => {
      if (!es.some((e) => e.isIntersecting)) return;
      io.disconnect();
      ws.forEach((w, i) => {
        w.animate([{ opacity: 0, transform: "translateY(0.3em)", filter: "blur(8px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }],
          { duration: 900, delay: i * 110, easing: OUT, fill: "backwards" }).finished.then(() => { w.style.opacity = ""; }, () => { w.style.opacity = ""; });
        w.style.opacity = "";
      });
    }, { threshold: 0.4 }).observe(last);
  }
})();
