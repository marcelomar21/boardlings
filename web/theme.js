// Boardlings theme: light and dark, and the turn between them. The screen
// becomes a checkerboard: one colour of squares flips over, then the other,
// starting near where you pressed. The theme changes underneath and the squares
// flip away in the same order. Drawn on one canvas, on the shared clock.

import { still, tween } from "./choreography.js";

const KEY = "boardlings-theme";
const TILES = {
  light: ["#f3f0ea", "#ebe7de"],
  dark: ["#191815", "#1f1d1a"],
};
const REACH = 130; // ms for the turn to get from the origin to the far corner
const SQUARE = 110; // ms the light squares of the checkerboard wait for the dark ones
const FLIP = 160; // ms for one tile to turn

const root = document.documentElement;

export function current() {
  return root.dataset.theme === "dark" ? "dark" : "light";
}

function saved() {
  try {
    const value = localStorage.getItem(KEY);
    return value === "dark" || value === "light" ? value : null;
  } catch {
    return null;
  }
}

function apply(theme) {
  root.dataset.theme = theme;
  root.style.colorScheme = theme;
}

/**
 * Applies a theme with no motion: the one given, else the saved one, else the
 * system one. Call it before the first paint.
 */
export function init(forced) {
  const wanted = forced === "dark" || forced === "light" ? forced : saved();
  apply(wanted ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"));
  return current();
}

function pointOf(origin) {
  if (origin && typeof origin.getBoundingClientRect === "function") {
    const r = origin.getBoundingClientRect();
    return [r.left + r.width / 2, r.top + r.height / 2];
  }
  if (origin && Number.isFinite(origin.clientX)) return [origin.clientX, origin.clientY];
  if (origin && Number.isFinite(origin.x)) return [origin.x, origin.y];
  return [innerWidth, 0];
}

let turning = null;

async function turn(theme, origin) {
  const width = innerWidth;
  const height = innerHeight;
  const ratio = Math.min(devicePixelRatio || 1, 2);
  const canvas = document.createElement("canvas");
  canvas.className = "bl-veil";
  canvas.setAttribute("aria-hidden", "true");
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const ctx = canvas.getContext("2d");
  ctx.scale(ratio, ratio);

  const size = Math.min(76, Math.max(40, Math.round(Math.max(width, height) / 18)));
  const [ox, oy] = pointOf(origin);
  const tiles = [];
  let far = 1;
  for (let row = 0; row * size < height; row++) {
    for (let col = 0; col * size < width; col++) {
      const cx = col * size + size / 2;
      const cy = row * size + size / 2;
      const reach = Math.hypot(cx - ox, cy - oy);
      far = Math.max(far, reach);
      tiles.push({ cx, top: row * size, reach, shade: (row + col) % 2 });
    }
  }
  const colors = TILES[theme];
  const total = REACH + SQUARE + FLIP;

  // open goes 0 -> 1 while covering and 1 -> 0 while uncovering
  const draw = (elapsed, covering) => {
    ctx.clearRect(0, 0, width, height);
    for (const tile of tiles) {
      const wait = (tile.reach / far) * REACH + tile.shade * SQUARE;
      const local = Math.min(1, Math.max(0, (elapsed - wait) / FLIP));
      const open = covering ? 1 - (1 - local) ** 3 : 1 - local ** 3;
      if (open <= 0) continue;
      const w = (size + 1) * open;
      ctx.fillStyle = colors[tile.shade];
      ctx.fillRect(tile.cx - w / 2, tile.top, w, size + 1);
    }
  };

  document.body.appendChild(canvas);
  await tween(total, (_, p) => draw(p * total, true));
  apply(theme);
  await tween(total, (_, p) => draw(p * total, false));
  canvas.remove();
}

/** Sets a theme. `origin` is the element, event or point the turn starts from. */
export function set(theme, origin) {
  const next = theme === "dark" ? "dark" : "light";
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // private mode: the choice just does not survive a reload
  }
  if (turning) return turning.then(() => set(next, origin));
  if (next === current()) return Promise.resolve(next);
  if (still()) {
    apply(next);
    return Promise.resolve(next);
  }
  turning = turn(next, origin).then(() => {
    turning = null;
    return next;
  });
  return turning;
}

/** Switches between light and dark. Resolves with the new theme. */
export function toggle(origin) {
  return set(current() === "dark" ? "light" : "dark", origin);
}
