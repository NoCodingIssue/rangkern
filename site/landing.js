const figures = document.querySelectorAll("[data-motion-source]");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const visible = new Set();
const revealThreshold = 0.18;

function sync(target) {
  target.toggleAttribute("data-playing", visible.has(target) && !reducedMotion.matches);
}

const observer = "IntersectionObserver" in window
  ? new IntersectionObserver((entries) => {
      for (const { target, intersectionRatio } of entries) {
        if (intersectionRatio >= revealThreshold) visible.add(target);
        if (intersectionRatio === 0) visible.delete(target);
        sync(target);
      }
    }, { threshold: [0, revealThreshold] })
  : null;

function syncVisible() {
  for (const target of visible) sync(target);
}

function syncTabVisibility() {
  document.documentElement.toggleAttribute("data-tab-hidden", document.hidden);
  for (const figure of figures) figure.toggleAttribute("data-tab-hidden", document.hidden);
}

reducedMotion.addEventListener("change", syncVisible);
document.addEventListener("visibilitychange", syncTabVisibility);
syncTabVisibility();

const motionStyle = `
  svg { display: block; width: 100%; height: 100%; }
  :host(:not([data-playing])) svg,
  :host(:not([data-playing])) svg * { animation: none !important; }
  :host([data-tab-hidden]) svg * { animation-play-state: paused !important; }

  @media (prefers-reduced-motion: no-preference) {
    :host([data-playing][data-figure="hero"]) .trace {
      stroke-dasharray: 420 420;
      animation: circuit-enter 1.02s .13s ease-out both;
    }
    :host([data-playing][data-figure="hero"]) .packet-left { animation: trace-left 1.08s .27s linear; }
    :host([data-playing][data-figure="hero"]) .packet-right { animation: trace-right 1.08s .46s linear; }
    :host([data-playing][data-figure="hero"]) .packet-left.trailing { animation-delay: .44s; }
    :host([data-playing][data-figure="hero"]) .packet-right.trailing { animation-delay: .51s; }
    :host([data-playing][data-figure="hero"]) .field { animation: initialize-field 1.6s ease-in-out both; }
    :host([data-playing][data-figure="hero"]) :is(.frame, .monolith) { animation: logo-enter .85s .45s ease-out both; }

    :host([data-playing][data-figure="latency"]) :is(text:not(.value), .track, .rule) {
      animation: figure-label .34s ease-out both;
    }
    :host([data-playing][data-figure="latency"]) .bar {
      animation: measured-bar .7s var(--delay) cubic-bezier(.2, .72, .36, 1) both;
    }
    :host([data-playing][data-figure="latency"]) .git-native { --delay: .27s; }
    :host([data-playing][data-figure="latency"]) .git-reference { --delay: .4s; }
    :host([data-playing][data-figure="latency"]) .media-native { --delay: .53s; }
    :host([data-playing][data-figure="latency"]) .media-reference { --delay: .66s; }
    :host([data-playing][data-figure="latency"]) .value { animation: figure-label .36s 1.08s ease-out both; }
    :host([data-figure="latency"]) .sweep { animation: none; }

    :host([data-playing][data-figure="wire"]) .text-profile {
      animation: measured-compression .95s .4s cubic-bezier(.28, .65, .33, 1) both;
    }
    :host([data-playing][data-figure="wire"]) .saved { animation: figure-label .7s .85s ease-out both; }
    :host([data-playing][data-figure="wire"]) .sweep { animation: scan 1.08s .88s ease-in-out; }
    :host([data-playing][data-figure="wire"]) .sweep.trailing { animation-delay: 1.36s; }
    :host([data-playing][data-figure="wire"]) .value { animation: figure-label .35s .13s ease-out both; }
    :host([data-playing][data-figure="wire"]) .text-profile + .value { animation-delay: 1.2s; }
    :host([data-playing][data-figure="wire"]) text.note:last-of-type { animation: figure-label .46s 1.7s ease-out both; }
    :host([data-playing][data-figure="wire"]) .delta { animation: figure-label .45s 2.15s ease-out both; }

    :host([data-playing][data-figure="architecture"]) .core {
      animation: core-signal 5s ease-in-out infinite;
    }
  }

  @keyframes circuit-enter {
    from { stroke-dashoffset: 420; opacity: .12; }
    to { stroke-dashoffset: 0; opacity: .46; }
  }
  @keyframes logo-enter {
    from { opacity: .18; }
    to { opacity: 1; }
  }
  @keyframes initialize-field {
    0% { opacity: .24; }
    62% { opacity: .86; }
    100% { opacity: .55; }
  }
  @keyframes figure-label {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  @keyframes measured-bar {
    from { transform: scaleX(0); }
    to { transform: scaleX(1); }
  }
  @keyframes measured-compression {
    from { transform: scaleX(1.609482316); }
    to { transform: scaleX(1); }
  }
  @keyframes core-signal {
    0%, 20%, 46%, 70%, 96%, 100% { stroke: var(--border); stroke-width: 1; }
    33%, 83% { stroke: var(--accent); stroke-width: 1.6; }
  }
`;

async function loadFigure(figure) {
  try {
    const response = await fetch(figure.dataset.motionSource, { mode: "same-origin" });
    if (!response.ok) return;
    const source = new DOMParser().parseFromString(await response.text(), "image/svg+xml");
    if (source.documentElement.localName !== "svg" || source.querySelector("parsererror")) return;
    const style = document.createElement("style");
    style.textContent = motionStyle;
    // Each shadow root keeps the existing SVG styles, gradients, and IDs local.
    figure.attachShadow({ mode: "open" }).append(style, document.importNode(source.documentElement, true));
    observer?.observe(figure);
  } catch {
    // Keep the HTML fallback when the SVG cannot be loaded.
  }
}

for (const section of document.querySelectorAll("[data-reveal]")) observer?.observe(section);
for (const figure of figures) loadFigure(figure);
