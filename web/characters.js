// Boardlings characters: eleven lathe-turned wooden pieces, drawn by hand as SVG.
// See docs/characters.md for the design rules. No images, fonts or libraries.

const NS = "http://www.w3.org/2000/svg";
const AXIS = 48; // every piece is symmetric around x = 48 in a 96 x 96 box
const FLOOR = 85;

export const KINDS = Object.freeze([
  "peg", "pawn", "spool", "bell", "skittle", "stack",
  "bead", "cone", "barrel", "goblet", "finial",
]);

export const STATES = Object.freeze(["idle", "working", "waiting", "away"]);

// Each profile is the right half of the silhouette, from the top of the axis
// down to the floor. x is the distance from the axis; the left half is mirrored.
//   face:   [y, eye distance from the axis]
//   paint:  horizontal bands [y0, y1] that were dipped or ringed in lacquer
//   groove: y of each turned groove
const SPEC = {
  peg: {
    profile: "M 0 22 C 12 22 19 30 19 42 L 20 80 Q 20 85 15 85",
    half: 20, face: [37, 6.5], paint: [[60, 90]], groove: [48],
  },
  pawn: {
    profile: "M 0 18 C 7.5 18 13 24 13 31 C 13 36.5 10 41 6.5 43.5 L 15 46 Q 16.5 48 15 50 L 9 52 C 11 62 20 70 22 79 Q 23 85 18 85",
    half: 23, face: [31, 5], paint: [[51.2, 90]], groove: [],
  },
  spool: {
    profile: "M 0 24 L 22 24 Q 24 24 24 26 L 24 30 Q 24 32 22 32 L 14 33 C 12 44 12 62 14 75 L 24 76 Q 26 76 26 78 L 26 83 Q 26 85 24 85",
    half: 26, face: [52, 5.5], paint: [[18, 32.6], [75.4, 90]], groove: [39, 67],
  },
  bell: {
    profile: "M 0 17 C 3 17 5 19 5 22 C 5 24 4 25.5 3 26.5 C 12 28 16 38 17 50 C 18 62 21 72 27 79 Q 28 85 23 85",
    half: 28, face: [51, 6.5], paint: [[66.5, 90]], groove: [29.5],
  },
  skittle: {
    profile: "M 0 18 C 6 18 9.5 22 9.5 27.5 C 9.5 33 6 36 6 41 C 6 48 21 52 21 66 C 21 75 17 80 14 83 Q 13.5 85 11 85",
    half: 21, face: [62, 7], paint: [[42.5, 46.5], [74, 90]], groove: [],
  },
  stack: {
    profile: "M 0 36 L 9 36 Q 14 36 14 41 L 14 46 Q 14 51 10 51 L 16 51 Q 21 51 21 56 L 21 63 Q 21 68 17 68 L 22 68 Q 27 68 27 73 L 27 80 Q 27 85 22 85",
    half: 27, face: [59, 7], paint: [[68, 90]], groove: [43.5],
  },
  bead: {
    profile: "M 0 35 C 12 35 22 45 22 57 C 22 66 17 73.5 11 77 L 14 79 L 14 83 Q 14 85 12 85",
    half: 22, face: [53, 8], paint: [[64, 90]], groove: [],
  },
  cone: {
    profile: "M 0 18 C 4 18 6 20.5 7 24 L 21 72 C 22 75 24.5 76 24.5 79 L 24.5 82 Q 24.5 85 21 85",
    half: 24.5, face: [49, 5.5], paint: [[62, 67], [76, 90]], groove: [31],
  },
  barrel: {
    profile: "M 0 28 L 14 28 Q 17.5 28 18 31 C 22 40 24 48 24 57 C 24 66 22 74 19 82 Q 18 85 15 85",
    half: 24, face: [56, 7.5], paint: [[37, 42.5], [70, 75.5]], groove: [32.5],
  },
  goblet: {
    profile: "M 0 24 L 20 24 Q 22.5 24 22.5 26.5 C 22.5 42 16 52 6 55 L 5 60 Q 9 63 5 66 L 5 71 C 8 74 19 76 20 80 L 20 83 Q 20 85 18 85",
    half: 22.5, face: [39, 7.5], paint: [[56.5, 90]], groove: [28.5],
  },
  finial: {
    profile: "M 0 16 C 1.5 24 4 28 10 34 C 18 41 23 49 23 58 C 23 67 18 73 12 76 L 16 77.5 Q 18 79 18 81 L 18 83 Q 18 85 16 85",
    half: 23, face: [56, 8], paint: [[68.5, 90]], groove: [40],
  },
};

const ARITY = { M: 2, L: 2, Q: 4, C: 6 };
const n = (v) => String(Math.round(v * 100) / 100);

function parse(profile) {
  const tokens = profile.trim().split(/[\s,]+/);
  const segments = [];
  for (let i = 0; i < tokens.length; ) {
    const command = tokens[i++];
    const count = ARITY[command];
    segments.push([command, ...tokens.slice(i, i + count).map(Number)]);
    i += count;
  }
  return segments;
}

// Builds the closed, mirrored outline from the right-half profile.
function outline(segments) {
  const right = (x, y) => `${n(AXIS + x)} ${n(y)}`;
  const left = (x, y) => `${n(AXIS - x)} ${n(y)}`;
  const end = (segment) => segment.slice(-2);
  let d = "";
  for (const [command, ...a] of segments) {
    d += command;
    for (let i = 0; i < a.length; i += 2) d += `${right(a[i], a[i + 1])} `;
  }
  d += `L${left(...end(segments[segments.length - 1]))} `;
  for (let k = segments.length - 1; k > 0; k--) {
    const [command, ...a] = segments[k];
    const to = left(...end(segments[k - 1]));
    if (command === "L") d += `L${to} `;
    else if (command === "Q") d += `Q${left(a[0], a[1])} ${to} `;
    else d += `C${left(a[2], a[3])} ${left(a[0], a[1])} ${to} `;
  }
  return `${d}Z`;
}

function svg(tag, attrs, children) {
  const el = document.createElementNS(NS, tag);
  if (attrs) for (const key in attrs) el.setAttribute(key, attrs[key]);
  if (children) for (const child of children) if (child) el.appendChild(child);
  return el;
}

// A horizontal band seen slightly from above: both edges sag like the rim of a cylinder.
function band(y0, y1, half, sag) {
  const l = n(AXIS - half - 2);
  const r = n(AXIS + half + 2);
  return `M${l} ${n(y0)} Q${AXIS} ${n(y0 + sag)} ${r} ${n(y0)} L${r} ${n(y1)} Q${AXIS} ${n(y1 + sag)} ${l} ${n(y1)} Z`;
}

function eye(x, y, r, small) {
  const w = r * 1.15;
  const side = x < AXIS ? -1 : 1;
  return svg("g", { class: "bl-eye" }, [
    svg("circle", { class: "bl-eye-open", cx: n(x), cy: n(y), r: n(r) }),
    small ? null : svg("circle", { class: "bl-glint", cx: n(x - r * 0.34), cy: n(y - r * 0.38), r: n(r * 0.3) }),
    svg("path", { class: "bl-eye-shut bl-lid", d: `M${n(x - w)} ${n(y + 0.6)} Q${n(x)} ${n(y + 2.2)} ${n(x + w)} ${n(y + 0.6)}` }),
    svg("path", { class: "bl-eye-joy bl-lid", d: `M${n(x - w)} ${n(y + 1.3)} Q${n(x)} ${n(y - 3.4)} ${n(x + w)} ${n(y + 1.3)}` }),
    svg("path", { class: "bl-eye-low bl-lid", d: `M${n(x + side * w)} ${n(y + 1.5)} L${n(x - side * w)} ${n(y - 1.2)}` }),
  ]);
}

let serial = 0;

/** A stable kind for a conversation id: the same id always gets the same piece. */
export function kindFor(threadId) {
  const text = String(threadId ?? "");
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return KINDS[(hash >>> 0) % KINDS.length];
}

/**
 * Creates one character. The returned element carries `data-state`
 * (idle | working | waiting | away); change it and the piece follows.
 */
export function create(kind, { size = 48, state = "idle" } = {}) {
  const name = SPEC[kind] ? kind : KINDS[0];
  const spec = SPEC[name];
  const small = size < 40;
  const id = ++serial;
  const segments = parse(spec.profile);
  const top = segments[0][2];
  const shape = outline(segments);
  const { half } = spec;
  const [faceY, eyeGap] = spec.face;
  const eyeR = small ? 3.8 : 2.9;
  const gap = small ? Math.max(eyeGap, 6.3) : eyeGap;
  const sag = small ? 0 : 1.6;
  const clip = `bl-c${id}`;
  const lacquer = `bl-p${id}`;
  const volume = `bl-v${id}`;
  const paint = spec.paint.map(([y0, y1]) => band(y0, y1, half, sag)).join(" ");
  const orbitY = Math.min(faceY + 13, 75);

  const body = svg("g", { class: "bl-body" }, [
    svg("path", { class: "bl-wood", d: shape }),
    svg("g", { "clip-path": `url(#${clip})` }, [
      small ? null : svg("path", {
        class: "bl-grain",
        d: `M${n(AXIS - half * 0.3)} ${top} Q${n(AXIS - half * 0.55)} ${n((top + FLOOR) / 2)} ${n(AXIS - half * 0.28)} ${FLOOR}`
          + ` M${n(AXIS + half * 0.22)} ${top} Q${n(AXIS + half * 0.05)} ${n((top + FLOOR) / 2)} ${n(AXIS + half * 0.3)} ${FLOOR}`
          + ` M${n(AXIS + half * 0.62)} ${top} Q${n(AXIS + half * 0.5)} ${n((top + FLOOR) / 2)} ${n(AXIS + half * 0.7)} ${FLOOR}`,
      }),
      svg("path", { class: "bl-paint", d: paint }),
      small ? null : svg("g", { "clip-path": `url(#${lacquer})` }, [
        svg("path", { class: "bl-gloss", d: `M${n(AXIS - half * 0.52)} ${top} V${FLOOR}` }),
      ]),
      ...(small ? [] : spec.groove.flatMap((y) => [
        svg("path", { class: "bl-groove", d: `M${n(AXIS - half - 2)} ${n(y)} Q${AXIS} ${n(y + sag)} ${n(AXIS + half + 2)} ${n(y)}` }),
        svg("path", { class: "bl-groove-lit", d: `M${n(AXIS - half - 2)} ${n(y + 1.1)} Q${AXIS} ${n(y + 1.1 + sag)} ${n(AXIS + half + 2)} ${n(y + 1.1)}` }),
      ])),
      svg("rect", { x: n(AXIS - half - 2), y: top - 2, width: n(half * 2 + 4), height: FLOOR - top + 4, fill: `url(#${volume})` }),
    ]),
    svg("path", { class: "bl-edge", d: shape }),
    svg("g", { class: "bl-eyes" }, [
      eye(AXIS - gap, faceY, eyeR, small),
      eye(AXIS + gap, faceY, eyeR, small),
    ]),
  ]);

  const bead = (layer) => svg("g", { class: `bl-orbit bl-orbit-${layer}` }, [
    svg("g", { class: "bl-orbit-x" }, [
      svg("circle", { class: "bl-orbit-bead", cx: AXIS, cy: n(orbitY), r: small ? 6.4 : 3.8 }),
    ]),
  ]);

  const art = svg("svg", {
    class: "bl-art", viewBox: "0 0 96 96", width: size, height: size,
    "aria-hidden": "true", focusable: "false",
  }, [
    svg("defs", null, [
      svg("clipPath", { id: clip }, [svg("path", { d: shape })]),
      svg("clipPath", { id: lacquer }, [svg("path", { d: paint })]),
      svg("linearGradient", { id: volume, gradientUnits: "userSpaceOnUse", x1: n(AXIS - half), x2: n(AXIS + half), y1: 0, y2: 0 }, [
        svg("stop", { offset: "0", "stop-color": "#2a1a0c", "stop-opacity": "0.14" }),
        svg("stop", { offset: "0.24", "stop-color": "#fff", "stop-opacity": "0.2" }),
        svg("stop", { offset: "0.5", "stop-color": "#fff", "stop-opacity": "0" }),
        svg("stop", { offset: "0.78", "stop-color": "#2a1a0c", "stop-opacity": "0.08" }),
        svg("stop", { offset: "1", "stop-color": "#2a1a0c", "stop-opacity": "0.3" }),
      ]),
    ]),
    svg("ellipse", { class: "bl-shadow", cx: AXIS, cy: FLOOR + 1, rx: n(half * 0.92), ry: small ? 4 : 3 }),
    bead("back"),
    svg("g", { class: "bl-rig" }, [
      svg("g", { class: "bl-hop" }, [
        body,
        svg("g", { class: "bl-ping" }, [
          svg("circle", { class: "bl-ping-ring", cx: AXIS, cy: n(top - 8), r: small ? 6.5 : 4.6 }),
          svg("circle", { class: "bl-ping-wave", cx: AXIS, cy: n(top - 8), r: small ? 6.5 : 4.6 }),
        ]),
      ]),
    ]),
    bead("front"),
  ]);

  const el = document.createElement("span");
  el.className = `bl bl-k-${name}${small ? " bl-small" : ""}`;
  el.dataset.kind = name;
  el.dataset.state = STATES.includes(state) ? state : "idle";
  el.setAttribute("role", "img");
  el.setAttribute("aria-label", name);
  // Geometry the stylesheet needs for the postures. Set through the CSSOM,
  // which a strict style-src allows; there is no style attribute in markup.
  el.style.setProperty("--bl-half", `${n(half)}px`);
  el.style.setProperty("--bl-tall", `${n(FLOOR - top)}px`);
  el.style.setProperty("--bl-reach", `${n(half + 4.5)}px`);
  el.style.setProperty("--bl-phase", `${-((id * 1.37) % 7).toFixed(2)}s`);
  el.appendChild(art);
  return el;
}

const reactions = new WeakMap();
const REACTION_MS = { happy: 1500, sad: 1900 };

/** A short reaction on top of the current state. Resolves when the piece is back to normal. */
export function react(el, mood) {
  if (!el || !REACTION_MS[mood]) return Promise.resolve();
  const running = reactions.get(el);
  if (running) {
    clearTimeout(running.timer);
    running.done();
  }
  return new Promise((resolve) => {
    const done = () => {
      reactions.delete(el);
      if (el.dataset.react === mood) delete el.dataset.react;
      resolve();
    };
    // Re-trigger the keyframes when the same mood is asked twice in a row.
    delete el.dataset.react;
    void el.offsetWidth;
    el.dataset.react = mood;
    reactions.set(el, { done, timer: setTimeout(done, REACTION_MS[mood]) });
  });
}

// The name, drawn with one round stroke. The "o" is a piece looking back at you
// and the dot of the "i" is the lacquer.
const LETTERS = {
  b: [28, "M3.5 6 V46.5 M24.5 36 A10.5 10.5 0 1 1 3.5 36 A10.5 10.5 0 1 1 24.5 36"],
  o: [28, "M24.5 36 A10.5 10.5 0 1 1 3.5 36 A10.5 10.5 0 1 1 24.5 36"],
  a: [28, "M24.5 25.5 V46.5 M24.5 36 A10.5 10.5 0 1 1 3.5 36 A10.5 10.5 0 1 1 24.5 36"],
  r: [22.5, "M3.5 25.5 V46.5 M3.5 36 A10.5 10.5 0 0 1 19 26.8"],
  d: [28, "M24.5 6 V46.5 M24.5 36 A10.5 10.5 0 1 1 3.5 36 A10.5 10.5 0 1 1 24.5 36"],
  l: [7, "M3.5 6 V46.5"],
  i: [7, "M3.5 25.5 V46.5"],
  n: [28, "M3.5 25.5 V46.5 M3.5 36 A10.5 10.5 0 0 1 24.5 36 V46.5"],
  g: [28, "M24.5 25.5 V53 A10.5 10.5 0 0 1 6.6 60.4 M24.5 36 A10.5 10.5 0 1 1 3.5 36 A10.5 10.5 0 1 1 24.5 36"],
  s: [21, "M16.6 28.6 A6.6 5.25 0 1 0 10.5 36 A6.6 5.25 0 1 1 4.4 43.4"],
};

/** The wordmark as an SVG element. It takes the text color of where it is placed. */
export function wordmark({ height = 28 } = {}) {
  const word = "boardlings";
  const spacing = 5.5;
  const parts = [];
  let x = 0;
  for (const letter of word) {
    const [advance, d] = LETTERS[letter];
    const group = svg("g", { transform: `translate(${n(x)} 0)` }, [svg("path", { class: "bl-word-stroke", d })]);
    if (letter === "o") {
      group.appendChild(svg("circle", { class: "bl-word-eye", cx: 10.2, cy: 35.4, r: 2.1 }));
      group.appendChild(svg("circle", { class: "bl-word-eye", cx: 17.8, cy: 35.4, r: 2.1 }));
    }
    if (letter === "i") group.appendChild(svg("circle", { class: "bl-word-dot", cx: 3.5, cy: 11.5, r: 4.4 }));
    parts.push(group);
    x += advance + spacing;
  }
  const width = x - spacing;
  const el = svg("svg", {
    class: "bl-wordmark", viewBox: `0 0 ${n(width)} 68`,
    width: n((height * width) / 68), height, role: "img", "aria-label": "Boardlings",
  }, parts);
  return el;
}
