const figures = document.querySelectorAll("[data-motion-source]");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const visible = new Set();

function sync(figure) {
  figure.toggleAttribute("data-playing", visible.has(figure) && !reducedMotion.matches && !document.hidden);
}

const observer = "IntersectionObserver" in window
  ? new IntersectionObserver((entries) => {
      for (const { target, intersectionRatio } of entries) {
        if (intersectionRatio >= 0.16) visible.add(target);
        if (intersectionRatio === 0) visible.delete(target);
        sync(target);
      }
    }, { threshold: [0, 0.16] })
  : null;

function syncVisible() {
  for (const figure of visible) sync(figure);
}

reducedMotion.addEventListener("change", syncVisible);
document.addEventListener("visibilitychange", syncVisible);

const motionStyle = `
  svg { display: block; width: 100%; height: 100%; }
  :host(:not([data-playing])) svg,
  :host(:not([data-playing])) svg * { animation: none !important; }
  @media (prefers-reduced-motion: no-preference) {
    :host([data-playing]) svg { animation: viewport-enter 440ms ease-out both; }
  }
  @keyframes viewport-enter {
    from { opacity: .64; transform: translateY(7px); }
    to { opacity: 1; transform: translateY(0); }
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

for (const figure of figures) loadFigure(figure);
