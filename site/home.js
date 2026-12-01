// rupertlibrarian.com/roberto: the found/removed handle and the ways to
// replace. Everything else works without it.

const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;

// MARK: - Found and removed

(() => {
  const box = document.querySelector(".daynight");
  if (!box) return;
  const handle = box.querySelector(".handle");
  const set = (pct) => box.style.setProperty("--split", `${Math.max(4, Math.min(96, pct))}%`);
  const fromEvent = (e) => {
    const r = box.getBoundingClientRect();
    set(((e.clientX - r.left) / r.width) * 100);
  };
  let dragging = false;
  let touched = false;
  box.addEventListener("pointerdown", (e) => {
    dragging = touched = true;
    box.setPointerCapture(e.pointerId);
    fromEvent(e);
  });
  box.addEventListener("pointermove", (e) => dragging && fromEvent(e));
  const stop = () => (dragging = false);
  box.addEventListener("pointerup", stop);
  box.addEventListener("pointercancel", stop);
  handle.addEventListener("keydown", (e) => {
    const now = parseFloat(getComputedStyle(box).getPropertyValue("--split")) || 50;
    if (e.key === "ArrowLeft") set(now - 5);
    else if (e.key === "ArrowRight") set(now + 5);
    else return;
    touched = true;
  });

  // A slow sweep when it first comes into view: across, then back.
  if (reduceMotion) return;
  const sweep = (from, to, ms) =>
    new Promise((done) => {
      const start = performance.now();
      const step = (t) => {
        if (touched) return done();
        const k = Math.min(1, (t - start) / ms);
        const ease = k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2;
        set(from + (to - from) * ease);
        k < 1 ? requestAnimationFrame(step) : done();
      };
      requestAnimationFrame(step);
    });
  new IntersectionObserver((entries, obs) => {
    if (!entries[0].isIntersecting) return;
    obs.disconnect();
    sweep(50, 70, 1600).then(() => sweep(70, 34, 2200)).then(() => sweep(34, 50, 1400));
  }, { threshold: 0.5 }).observe(box);
})();

// MARK: - Ways to replace

(() => {
  const body = document.querySelector(".letter-body");
  if (!body) return;
  const names = { labels: "Numbered labels", word: "The same word everywhere", stripe: "Black stripes", original: "Not redacted yet" };
  const tabs = [...document.querySelectorAll(".langs [data-style]")];
  const order = tabs.map((b) => b.dataset.style);
  let timer;
  function show(style) {
    body.dataset.style = style;
    for (const b of tabs) b.setAttribute("aria-pressed", String(b.dataset.style === style));
    document.querySelector("[data-style-name]").textContent = names[style];
    for (const s of body.querySelectorAll("s"))
      s.textContent = style === "labels" ? s.dataset.l : style === "word" ? "{REDACTED}" : style === "stripe" ? "" : s.dataset.o;
  }
  for (const b of tabs)
    b.addEventListener("click", () => {
      clearInterval(timer); // the visitor chose; stop the tour
      show(b.dataset.style);
    });
  if (reduceMotion) return;
  new IntersectionObserver((entries, obs) => {
    if (!entries[0].isIntersecting) return;
    obs.disconnect();
    timer = setInterval(() => show(order[(order.indexOf(body.dataset.style) + 1) % order.length]), 3200);
  }, { threshold: 0.4 }).observe(body);
})();
