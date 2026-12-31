// Boardlings choreography: how cards and pieces move. Every scripted motion in
// the page runs on the single clock below. With reduced motion, or while the
// tab is hidden, each call jumps straight to its final state.

import { react } from "./characters.js";

// ---------- the one clock ----------

const subscribers = new Set();
let frameId = 0;

function frame(now) {
  frameId = 0;
  for (const fn of [...subscribers]) fn(now);
  if (subscribers.size && !frameId) frameId = requestAnimationFrame(frame);
}

function subscribe(fn) {
  subscribers.add(fn);
  if (!frameId) frameId = requestAnimationFrame(frame);
  return () => subscribers.delete(fn);
}

export const clock = Object.freeze({
  subscribe,
  get running() { return subscribers.size > 0; },
});

const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** True when motion must be skipped: the final state is applied at once. */
export function still() {
  return calm.matches || document.hidden;
}

const jobs = new Set();

/**
 * Runs `update(eased, raw)` from 0 to 1 over `ms` on the shared clock.
 * `update(1, 1)` is always the last call, so it must leave the final state.
 */
export function tween(ms, update, ease = (p) => p, owner = null) {
  return new Promise((resolve) => {
    if (still() || ms <= 0) {
      update(1, 1);
      resolve();
      return;
    }
    let start = 0;
    let stop = () => {};
    const job = {
      owner,
      end() {
        stop();
        jobs.delete(job);
        update(1, 1);
        resolve();
      },
    };
    stop = subscribe((now) => {
      if (!start) start = now;
      const p = (now - start) / ms;
      if (p >= 1) job.end();
      else update(ease(p), p);
    });
    jobs.add(job);
  });
}

function flush() {
  for (const job of [...jobs]) job.end();
}
document.addEventListener("visibilitychange", () => { if (document.hidden) flush(); });
calm.addEventListener("change", () => { if (calm.matches) flush(); });

const outCubic = (p) => 1 - (1 - p) ** 3;
const inOutCubic = (p) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2);
// Leaves at once, like something shoved, and eases into its place.
const shove = (p) => (p < 0.35 ? (p / 0.35) ** 2 * 0.3 : 0.3 + 0.7 * (1 - (1 - (p - 0.35) / 0.65) ** 1.6));
const inQuad = (p) => p * p;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

// ---------- small helpers ----------

// One motion at a time per card: calls on the same card run in order. Each gets `run`, a tween that belongs to the card.
const queues = new WeakMap();
const turns = new WeakMap(); // how often a card was halted: what was asked of it before the last time only runs to its end
function queued(card, task) {
  const turn = turns.get(card) ?? 0;
  const run = (ms, update, ease) => tween((turns.get(card) ?? 0) === turn ? ms : 0, update, ease, card);
  const before = queues.get(card) ?? Promise.resolve();
  const next = before.then(() => task(run), () => task(run));
  queues.set(card, next.catch(() => {}));
  return next;
}

const rectOf = (target) => (typeof target.getBoundingClientRect === "function" ? target.getBoundingClientRect() : target);

function pose(el, { x = 0, y = 0, r = 0, s = 1 } = {}) {
  const rest = x === 0 && y === 0 && r === 0 && s === 1;
  el.style.transform = rest ? "" : `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) rotate(${r.toFixed(2)}deg) scale(${s.toFixed(4)})`;
}

const sizeOf = (piece) => Number(piece.firstElementChild?.getAttribute("width")) || piece.getBoundingClientRect().width || 96;
const pieceOn = (card) => card.querySelector(":scope > .bl-seat > .bl");

// A rigid piece does not squash: it rocks on its base until it comes to rest.
function wobble(run, piece, degrees, ms = 520, base = {}) {
  return run(ms, (_, p) => pose(piece, { ...base, r: degrees * (1 - p) ** 2 * Math.sin(p * Math.PI * 5) }));
}

// The small ring a piece leaves where it lands.
function tok(piece) {
  if (still()) return;
  const ring = document.createElement("span");
  ring.className = "bl-tok";
  piece.appendChild(ring);
  tween(380, (e) => {
    ring.style.opacity = String(0.5 * (1 - e));
    ring.style.transform = `scale(${(0.7 + e).toFixed(3)})`;
  }, outCubic).then(() => ring.remove());
}

// Takes the card out of the flow for the trip, so no scrolling column clips it.
const pins = new WeakMap();
function pin(card, rect) {
  pins.get(card)?.();
  const style = card.style;
  const keys = ["position", "left", "top", "width", "height", "margin", "boxSizing"];
  const saved = keys.map((key) => [key, style[key]]);
  const slot = document.createElement("div");
  slot.className = "bl-slot";
  slot.setAttribute("aria-hidden", "true");
  slot.style.width = `${rect.width}px`;
  slot.style.height = `${rect.height}px`;
  slot.style.margin = getComputedStyle(card).margin;
  card.before(slot);
  style.position = "fixed";
  style.left = `${rect.left}px`;
  style.top = `${rect.top}px`;
  style.width = `${rect.width}px`;
  style.height = `${rect.height}px`;
  style.margin = "0";
  style.boxSizing = "border-box";
  // A transformed or contained ancestor moves the origin of "fixed": correct for it.
  const got = card.getBoundingClientRect();
  if (Math.abs(got.left - rect.left) > 0.5 || Math.abs(got.top - rect.top) > 0.5) {
    style.left = `${2 * rect.left - got.left}px`;
    style.top = `${2 * rect.top - got.top}px`;
  }
  const undo = () => {
    if (pins.get(card) !== undo) return; // already back in the flow
    pins.delete(card);
    slot.remove();
    for (const [key, value] of saved) style[key] = value;
  };
  undo.slot = slot;
  pins.set(card, undo);
  return undo;
}

// ---------- the piece on its square ----------

function vacate(card) {
  card.querySelector(":scope > .bl-seat")?.remove();
  card.style.removeProperty("--bl-piece");
  delete card.dataset.blWorker;
}

/** Puts a piece on the card's square at once, with no motion. */
export function seat(card, characterEl) {
  let square = card.querySelector(":scope > .bl-seat");
  if (!square) {
    square = document.createElement("span");
    square.className = "bl-seat";
    card.prepend(square);
  }
  card.style.setProperty("--bl-piece", `${sizeOf(characterEl)}px`);
  card.dataset.blWorker = "";
  if (characterEl.parentNode !== square) {
    const before = characterEl.closest("[data-bl-worker]");
    square.replaceChildren(characterEl);
    if (before && before !== card) vacate(before);
  }
  return square;
}

/** A piece is set down on the card, the way a hand places it, and starts working. */
export function workOn(card, characterEl) {
  return queued(card, async (run) => {
    seat(card, characterEl);
    const drop = sizeOf(characterEl) * 0.5;
    characterEl.dataset.blBusy = "";
    await run(240, (e) => {
      pose(characterEl, { y: -drop * (1 - e), s: 1 + 0.1 * (1 - e) });
      characterEl.style.opacity = String(Math.min(1, e * 3));
    }, inQuad);
    characterEl.style.opacity = "";
    characterEl.dataset.state = "working";
    tok(characterEl);
    await wobble(run, characterEl, 8);
    delete characterEl.dataset.blBusy;
  });
}

// From its place in the crew to its square on the card, or back: one hop over the board, growing or shrinking on the way.
// `e` runs from the card (0) to the place in the crew (1).
function across(piece, home) {
  const at = piece.getBoundingClientRect(), to = rectOf(home);
  const x = to.left + to.width / 2 - (at.left + at.width / 2), y = to.top + to.height / 2 - (at.top + at.height / 2);
  const far = Math.hypot(x, y), small = clamp((to.width * 0.78) / (at.width || 1), 0.35, 1), high = Math.min(70, 18 + far * 0.14), lean = x < 0 ? 9 : -9;
  const sink = at.height * 0.385 * (1 - small); // a piece shrinks towards its base, so its middle goes down by this much
  return { ms: clamp(260 + far * 0.6, 340, 760), to: (e, p) => pose(piece, { x: x * e, y: (y - sink) * e - high * Math.sin(Math.PI * p), s: 1 + (small - 1) * e, r: lean * Math.sin(Math.PI * p) }) };
}

/**
 * The piece is picked up and the card gets its lane back. With `home`, the
 * rectangle of its place in the crew, it hops back there instead of being lifted away.
 */
export function leave(card, characterEl = pieceOn(card), { home = null } = {}) {
  return queued(card, async (run) => {
    if (characterEl && home && !still()) {
      const trip = across(characterEl, home);
      characterEl.dataset.blBusy = "";
      card.dataset.blAway = "";
      await run(trip.ms, (e, p) => trip.to(e, p), inOutCubic);
      characterEl.remove();
      pose(characterEl);
      delete characterEl.dataset.blBusy;
      delete card.dataset.blAway;
    } else if (characterEl) {
      const lift = sizeOf(characterEl) * 0.4;
      await run(200, (e) => {
        pose(characterEl, { y: -lift * e, s: 1 + 0.08 * e });
        characterEl.style.opacity = String(1 - e);
      }, inQuad);
      characterEl.remove();
      characterEl.style.opacity = "";
      pose(characterEl);
    }
    vacate(card);
  });
}

/**
 * The piece leaves its card on its own, while the card goes on to something else: the card gets its lane back at once, and a copy of
 * the piece hops over the board to `home`, the rectangle of its place in the crew. Without `home` it is only taken off.
 */
export function sendHome(card, characterEl = pieceOn(card), home = null) {
  const at = characterEl && card.contains(characterEl) ? characterEl.getBoundingClientRect() : null;
  vacate(card);
  if (!at || !at.width || !home || still()) return Promise.resolve();
  const copy = characterEl.cloneNode(true);
  pose(copy);
  delete copy.dataset.look;
  copy.dataset.blBusy = "";
  Object.assign(copy.style, { position: "fixed", left: `${at.left}px`, top: `${at.top}px`, margin: "0", opacity: "" });
  (document.getElementById("stage") ?? document.body).append(copy);
  const trip = across(copy, home);
  return tween(trip.ms, (e, p) => trip.to(e, p), inOutCubic).then(() => copy.remove());
}

// ---------- moving a card ----------

const held = new WeakMap();

function rest(card) {
  pins.get(card)?.();
  held.delete(card);
  pose(card);
  card.style.opacity = "";
  delete card.dataset.blMoving;
  delete card.dataset.blHeld;
  delete card.dataset.blAway;
  const piece = pieceOn(card);
  if (piece) { pose(piece); piece.style.opacity = ""; delete piece.dataset.look; delete piece.dataset.blBusy; }
}

/**
 * Ends at once whatever a card is in the middle of, and leaves it at rest in its place in the page. Something newer is to be done
 * with it: what was asked before runs to its end without motion, and what is asked next starts from a card that stands still.
 */
export function halt(card) {
  turns.set(card, (turns.get(card) ?? 0) + 1);
  for (const job of [...jobs]) if (job.owner === card) job.end();
  rest(card);
  return queued(card, async () => rest(card)); // once more, after the last word of what was running
}

/**
 * Slides a card from where it was to where it now is. `from` and `to` are
 * rectangles (or elements); `to` defaults to the card's current place. The
 * card stays level, but for a slight lean into a sideways trip. There its
 * piece hops off the square and shoves the card from behind; on a short or
 * vertical one it rides along.
 * Resolves with the card raised over its new place: call `settle` next.
 * With `home`, the rectangle of the piece's place in the crew, the piece
 * first hops from there onto the card, where the card still is.
 * With `after`, the card waits that long where it was before it leaves, so
 * cards that go together leave one after the other. With `emerge`, it comes
 * into sight first: it started where nobody could see it. With `sink`, its
 * new place is out of sight: `to` is the edge on that side, where it fades.
 */
export function carry(card, from, to, characterEl, { home = null, after = 0, emerge = false, sink = false } = {}) {
  return queued(card, async (run) => {
    // Whatever else was moving it, a neighbour making room for one, would show over the place it leaves from.
    for (const motion of card.getAnimations()) motion.cancel();
    const a = rectOf(from);
    const b = rectOf(to ?? card);
    const dx = a.left - b.left;
    const dy = a.top - b.top;
    const distance = Math.hypot(dx, dy);
    const piece = characterEl && card.contains(characterEl) ? characterEl : null;
    const heading = dx < 0 ? 1 : -1;
    const state = { piece, ox: 0, oy: 0, heading, pushed: false };
    held.set(card, state);

    card.dataset.blMoving = "";
    card.dataset.blHeld = "";
    const unpin = pin(card, b);
    pose(card, { x: dx, y: dy });
    // Its place may move while it is on its way: the page scrolls, or the line it is headed for changes. It lands where its place is by then.
    const drift = () => { if (sink) return [0, 0]; const now = unpin.slot.getBoundingClientRect(); return now.width ? [now.left - b.left, now.top - b.top] : [0, 0]; };

    if (piece) {
      piece.dataset.blBusy = "";
      if (Math.abs(dx) > Math.abs(dy) * 0.5 && distance > 40) {
        const c = card.getBoundingClientRect();
        const s = piece.getBoundingClientRect();
        state.pushed = true;
        state.ox = heading > 0 ? c.left + s.width * 0.14 - s.right : c.right - s.width * 0.14 - s.left;
        state.oy = c.bottom - s.height * 0.04 - s.bottom;
        piece.dataset.look = heading > 0 ? "right" : "left";
      }
    }
    const { ox, oy, pushed } = state;
    const high = piece ? sizeOf(piece) * 0.2 : 0;

    if (emerge && !still()) {
      await run(180, (e) => {
        pose(card, { x: dx, y: dy + 28 * (1 - e) });
        card.style.opacity = String(e);
      }, outCubic);
      card.style.opacity = "";
    }
    if (after > 0) await run(after, () => {});

    // the piece comes over from the crew, and lands on its square
    if (piece && home && !still()) {
      const trip = across(piece, home);
      trip.to(1, 0);
      await run(trip.ms, (e, p) => trip.to(1 - e, p), inOutCubic);
      pose(piece);
      tok(piece);
      await wobble(run, piece, 7, 300);
    }

    // lift, and the piece jumps down behind the card
    await run(190, (e, p) => {
      pose(card, { x: dx, y: dy, s: 1 + 0.03 * e });
      if (pushed) pose(piece, { x: ox * e, y: oy * e - high * 2 * Math.sin(Math.PI * p), r: heading * 10 * e });
    }, outCubic);

    // the trip
    const ms = clamp(260 + distance * 0.9, 380, 900);
    const hops = Math.max(2, Math.round(ms / 175));
    await run(ms, (e, p) => {
      const [tx, ty] = drift();
      pose(card, { x: dx * (1 - e) + tx * e, y: dy * (1 - e) + ty * e, s: 1.03, r: pushed ? heading * 1.5 * Math.sin(Math.PI * p) : 0 });
      if (pushed) {
        const bounce = Math.abs(Math.sin(Math.PI * hops * p));
        pose(piece, { x: ox, y: oy - high * bounce, r: heading * (11 - 7 * bounce) });
      } else if (piece) {
        pose(piece, { r: 6 * Math.sin(p * Math.PI * 3) * (1 - p) });
      }
    }, shove);

    if (sink && !still()) await run(180, (e) => { card.style.opacity = String(1 - e); }, outCubic);
    card.style.opacity = "";
    unpin();
    pose(card, { s: 1.03 });
    if (pushed) pose(piece, { x: ox, y: oy, r: heading * 4 });
  });
}

/** The card drops into place with a clack and its piece hops back on the square. */
export function settle(card, characterEl) {
  return queued(card, async (run) => {
    const state = held.get(card) ?? {};
    held.delete(card);
    const piece = state.piece ?? (characterEl && card.contains(characterEl) ? characterEl : null);
    card.dataset.blMoving = "";
    delete card.dataset.blHeld;

    await run(210, (e, p) => pose(card, { s: 1 + 0.03 * (1 - e) - 0.012 * Math.sin(Math.PI * p) }), outCubic);
    pose(card);

    if (piece) {
      if (state.pushed) {
        const { ox, oy, heading } = state;
        const high = sizeOf(piece) * 0.3;
        await run(260, (e, p) => pose(piece, {
          x: ox * (1 - e),
          y: oy * (1 - e) - high * Math.sin(Math.PI * p),
          r: heading * 4 * (1 - e),
        }), inOutCubic);
      }
      delete piece.dataset.look;
      tok(piece);
      await wobble(run, piece, state.pushed ? 7 : 4, state.pushed ? 520 : 380);
      delete piece.dataset.blBusy;
    }
    delete card.dataset.blMoving;
  });
}

// ---------- outcomes ----------

const NS = "http://www.w3.org/2000/svg";
const SEALS = {
  done: { ring: "", line: "M9.4 15.5 L13.2 19.3 L20.8 11.2" },
  returned: { ring: "2.6 3.4", line: "M19.5 19.6 H13.2 A3.9 3.9 0 0 1 13.2 11.8 H20 M17.2 8.8 L20.4 11.8 L17.2 14.8" },
};

function seal(card, kind) {
  const draw = (tag, attrs) => {
    const el = document.createElementNS(NS, tag);
    for (const key in attrs) el.setAttribute(key, attrs[key]);
    return el;
  };
  clearMark(card);
  card.dataset.blOutcome = kind;
  const el = document.createElement("span");
  el.className = "bl-seal";
  el.dataset.kind = kind;
  const art = draw("svg", { viewBox: "0 0 30 30", "aria-hidden": "true", focusable: "false" });
  const ring = draw("circle", { class: "bl-seal-line", cx: 15, cy: 15, r: 11.5 });
  if (SEALS[kind].ring) ring.setAttribute("stroke-dasharray", SEALS[kind].ring);
  art.append(
    draw("circle", { class: "bl-seal-ink", cx: 15, cy: 15, r: 11.5 }),
    ring,
    draw("path", { class: "bl-seal-line bl-seal-sign", d: SEALS[kind].line }),
  );
  el.appendChild(art);
  card.appendChild(el);
  pose(el, { r: -8 });
  return el;
}

/** Puts the stamp ("done") or the return mark ("returned") on a card at once, with no motion. */
export function mark(card, kind) {
  if (SEALS[kind]) seal(card, kind);
}

/** Removes the stamp or the return mark from a card. */
export function clearMark(card) {
  card.querySelector(":scope > .bl-seal")?.remove();
  delete card.dataset.blOutcome;
}

/** A finished card is stamped: the seal lands, the card gives under it, the piece cheers. */
export function complete(card) {
  return queued(card, async (run) => {
    const stamp = seal(card, "done");
    const ink = stamp.querySelector(".bl-seal-ink");
    const piece = pieceOn(card);
    card.dataset.blMoving = "";

    await run(150, (e) => {
      pose(stamp, { s: 2.4 - 1.4 * e, r: -20 + 12 * e });
      stamp.style.opacity = String(e);
    }, inQuad);
    stamp.style.opacity = "";
    if (piece) react(piece, "happy");

    await run(440, (e, p) => {
      pose(card, { s: 1 - 0.02 * (1 - p) ** 2 * Math.cos(p * Math.PI * 3) });
      ink.setAttribute("r", (11.5 + 9 * e).toFixed(2));
      ink.style.opacity = String(0.55 * (1 - e));
    }, outCubic);
    pose(card);
    delete card.dataset.blMoving;
  });
}

/** The work is ready and waits for an approval: no seal yet, only the piece that cheers. */
export function cheer(card) {
  return queued(card, async (run) => {
    const piece = pieceOn(card);
    if (!piece || still()) return;
    card.dataset.blMoving = "";
    react(piece, "happy");
    await run(780, () => {});
    delete card.dataset.blMoving;
  });
}

/** A card that came back recoils, gets the return mark, and its piece droops. */
export function sendBack(card) {
  return queued(card, async (run) => {
    const sign = seal(card, "returned").querySelector(".bl-seal-sign");
    const length = sign.getTotalLength();
    const piece = pieceOn(card);
    card.dataset.blMoving = "";
    sign.style.strokeDasharray = String(length);
    if (piece) react(piece, "sad");

    await run(560, (e, p) => {
      pose(card, { x: -15 * (1 - p) ** 2 * Math.sin(p * Math.PI * 3.5) });
      sign.style.strokeDashoffset = String(length * (1 - Math.min(1, e * 1.4)));
    }, outCubic);
    sign.style.strokeDasharray = "";
    sign.style.strokeDashoffset = "";
    pose(card);
    delete card.dataset.blMoving;
  });
}
