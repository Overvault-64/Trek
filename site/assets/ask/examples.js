// Interactive illustrations only. These examples never send a prompt or connect to a computer.
(() => {
  const cat = document.querySelector(".mascot");
  const result = document.querySelector(".pick-result");
  cat.disabled = false;
  cat.addEventListener("click", () => {
    const show = cat.getAttribute("aria-pressed") !== "true";
    cat.setAttribute("aria-pressed", String(show));
    result.textContent = show ? "Sunglasses on. Pick again to undo." : "Select mascot.svg";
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
})();
