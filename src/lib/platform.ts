export const isMac = /Mac/.test(navigator.userAgent);

/** Drives the title bar inset in index.css. */
export function markPlatform() {
  document.documentElement.dataset.platform = isMac ? "mac" : "other";
}

export const prefersReducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
