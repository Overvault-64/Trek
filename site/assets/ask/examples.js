// Interactive illustrations only. These examples never send a prompt or connect to a computer.
(() => {
  const cat = document.querySelector(".mascot");
  const result = document.querySelector(".pick-result");
  cat.disabled = false;
  cat.addEventListener("click", () => {
    const show = cat.getAttribute("aria-pressed") !== "true";
    cat.setAttribute("aria-pressed", String(show));
    result.textContent = show ? "Updated mascot.svg. Tap to undo." : "Select mascot.svg";
  });

  const run = document.querySelector(".send-test");
  const bench = document.querySelector(".bench");
  const status = document.querySelector(".machines [role=status]");
  const motion = matchMedia("(prefers-reduced-motion: no-preference)");
  function finish() {
    bench.classList.remove("running");
    bench.classList.add("complete");
    run.textContent = "Run again ↻";
    run.removeAttribute("aria-disabled");
    status.textContent = "The paired computer sent back the result. Tests passed.";
  }
  run.hidden = false;
  run.addEventListener("click", () => {
    if (bench.classList.contains("running")) return;
    if (!motion.matches) return finish();
    bench.classList.remove("complete");
    bench.classList.add("running");
    run.textContent = "Running tests…";
    run.setAttribute("aria-disabled", "true");
    status.textContent = "Running tests on the paired computer.";
  });
  const packet = bench.querySelector(".cable i");
  packet.addEventListener("animationend", finish);
  packet.addEventListener("animationcancel", finish);

  // Opening a slip takes you to that thread. Only a decision removes it.
  const inbox = document.querySelector("#inbox");
  const slips = inbox.querySelector(".slips");
  const count = inbox.querySelector(".waiting");
  const clear = inbox.querySelector(".all-clear");
  const notice = inbox.querySelector("[role=status]");
  for (const request of slips.querySelectorAll("button")) {
    const thread = document.getElementById(request.getAttribute("aria-controls"));
    const state = document.getElementById(thread.id.replace("-thread", "-state"));
    request.disabled = false;
    request.addEventListener("click", () => {
      slips.hidden = true;
      thread.hidden = false;
      const target = thread.querySelector(":checked") || thread.querySelector("input, button[type=submit]");
      target.focus();
    });
    thread.querySelector("button[type=button]").addEventListener("click", () => {
      thread.hidden = true;
      slips.hidden = false;
      request.focus();
    });
    thread.addEventListener("submit", event => {
      event.preventDefault();
      const choice = thread.querySelector(":checked")?.value;
      const decision = choice || event.submitter.value;
      state.textContent = decision;
      state.classList.add("resolved");
      request.hidden = true;
      thread.hidden = true;
      const next = slips.querySelector("button:not([hidden])");
      const outcome = choice ? "Player. " + choice + "." : "Store. Command " + decision.toLowerCase() + ".";
      notice.textContent = outcome + (next ? " One request left." : " No requests left.");
      count.textContent = next ? "1" : "0";
      if (next) {
        slips.hidden = false;
        next.focus();
      } else {
        clear.hidden = false;
        clear.querySelector("strong").focus();
      }
    });
  }
  inbox.classList.add("ready");
})();
