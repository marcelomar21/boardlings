// Small helpers. Nothing here keeps state, and nothing here turns text into markup:
// text from outside only ever goes through textContent.

/** Builds an element. `props` takes class, text, data, on, attributes and plain properties. */
export function h(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value == null || value === false) continue;
    if (key === "class") node.className = value;
    else if (key === "text") node.textContent = value;
    else if (key === "data") Object.assign(node.dataset, value);
    else if (key === "on") for (const [name, fn] of Object.entries(value)) node.addEventListener(name, fn);
    else node.setAttribute(key, value === true ? "" : String(value));
  }
  node.append(...children.filter((c) => c != null && c !== false));
  return node;
}

// Drawn on a 16 px grid. A leading "." marks a filled shape; the others are strokes.
const ICONS = {
  you: ["M2.5 3.5h11v7.5H8.2L5 13.6V11H2.5Z", "M8 5.4v2.4", ".M8 9.6h.01"],
  next: ["M3 4.5h10M3 8h7M3 11.5h4"],
  working: ["M9 1.8 3.8 9h3.6L7 14.2 12.2 7H8.6Z"],
  waiting: ["M4.5 2.5h7M4.5 13.5h7", "M5.2 2.5c0 3.4 5.6 4.2 5.6 11M10.8 2.5c0 3.4-5.6 4.2-5.6 11"],
  done: ["M3 8.6 6.4 12 13 4.6"],
  idle: ["M4 8h8"],
  resting: ["M5.8 3.6v8.8M10.2 3.6v8.8"],
  away: ["M12.8 9.6A5.2 5.2 0 1 1 6.4 3.2a4.2 4.2 0 0 0 6.4 6.4Z"],
  failed: ["M8 2.4 14.2 13H1.8Z", "M8 6.4v3", ".M8 11.2h.01"],
  search: ["M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9Z", "M10.4 10.4 13.6 13.6"],
  plus: ["M8 3v10M3 8h10"],
  close: ["M4 4l8 8M12 4l-8 8"],
  out: ["M9.5 2.8h3.7v3.7", "M13 3 7.6 8.4", "M11.4 9.4v3.8H2.8V4.6h3.8"],
  theme: ["M8 2a6 6 0 1 1 0 12A6 6 0 0 1 8 2Z", ".M8 2a6 6 0 0 1 0 12Z"],
  link: ["M6.6 9.4 9.4 6.6", "M7.4 4.6 9 3a2.8 2.8 0 0 1 4 4l-1.6 1.6", "M8.6 11.4 7 13a2.8 2.8 0 0 1-4-4l1.6-1.6"],
  pull: ["M4.5 5.6v4.8M4.5 5.6a1.6 1.6 0 1 0 0-3.2 1.6 1.6 0 0 0 0 3.2ZM4.5 13.6a1.6 1.6 0 1 0 0-3.2 1.6 1.6 0 0 0 0 3.2ZM11.5 13.6a1.6 1.6 0 1 0 0-3.2 1.6 1.6 0 0 0 0 3.2Z", "M11.5 10.4V6.8a2 2 0 0 0-2-2H7.4M9 3 7.2 4.8 9 6.6"],
  plug: ["M5.4 2.4v3M10.6 2.4v3M3.8 5.4h8.4v2.2a4.2 4.2 0 0 1-8.4 0ZM8 11.8v2.4"],
  day: ["M3 4h10v9.5H3Z", "M3 7.2h10M5.8 2.4v2.6M10.2 2.4v2.6"],
  person: ["M8 2.6a2.6 2.6 0 1 1 0 5.2 2.6 2.6 0 0 1 0-5.2Z", "M3.2 13.6c.5-2.6 2.4-4 4.8-4s4.3 1.4 4.8 4"],
  comment: ["M2.5 3.5h11v7.5H8.2L5 13.6V11H2.5Z", "M5.2 6.2h5.6M5.2 8.4h3.6"],
  archive: ["M2.5 3.5h11v3h-11Z", "M3.5 6.5v6.5h9V6.5", "M6.6 9h2.8"],
  draft: ["M3 13l.7-2.8 7-7 2.1 2.1-7 7Z", "M9.3 4.6l2.1 2.1"],
  door: ["M4 13.5v-11h8v11", "M2.2 13.5h11.6", ".M9.6 8.2h.01"],
  rules: ["M2.5 5h5.4M11.6 5h1.9M2.5 11h1.9M8.1 11h5.4", "M9.7 3.2a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6ZM6.2 9.2a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6Z"],
  retry: ["M13 8a5 5 0 1 1-1.6-3.7", "M13.2 2.4v3h-3"],
  ready: ["~M8 2.2a5.8 5.8 0 1 1 0 11.6A5.8 5.8 0 0 1 8 2.2Z", "M5.6 8.3 7.3 10l3.2-3.7"],
  shipped: ["M8 2.2a5.8 5.8 0 1 1 0 11.6A5.8 5.8 0 0 1 8 2.2Z", "M5.6 8.3 7.3 10l3.2-3.7"],
};
const SVG = "http://www.w3.org/2000/svg";
export function icon(name) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  for (const shape of ICONS[name] || []) {
    const path = document.createElementNS(SVG, "path"), dot = shape.endsWith("h.01"), fill = shape[0] === ".", dashed = shape[0] === "~";
    path.setAttribute("d", fill || dashed ? shape.slice(1) : shape);
    if (dashed) path.setAttribute("stroke-dasharray", "2.3 2.25");
    if (fill && !dot) path.setAttribute("class", "fill");
    if (dot) path.setAttribute("class", "dot");
    svg.append(path);
  }
  return svg;
}

/** Builds a drawing element. Sizes and dashes go in attributes: a strict style-src lets those through. */
export function draw(tag, attrs = {}, ...children) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attrs)) if (value != null && value !== false) node.setAttribute(key, String(value));
  node.append(...children.filter((c) => c != null && c !== false));
  return node;
}

/** The address if it is plain http or https, otherwise null. Everything else never becomes a link. */
export function safeUrl(value) {
  if (typeof value !== "string" || value.length > 2000) return null;
  try {
    const url = new URL(value);
    return (url.protocol === "https:" || url.protocol === "http:") && !url.username && !url.password ? url.href : null;
  } catch { return null; }
}
export function isLoopback(value) {
  const url = safeUrl(value);
  return !!url && /^(localhost|127(\.\d{1,3}){3}|\[::1\])$/.test(new URL(url).hostname);
}
/** The whole text is one address. */
export const isLink = (value) => typeof value === "string" && !/\s/.test(value.trim()) && !!safeUrl(value.trim());
/** The first address in a text, or null. In a sentence, the punctuation around it is not part of it. */
export function linkIn(value) {
  if (isLink(value)) return safeUrl(value.trim());
  for (const [, word] of String(value ?? "").matchAll(/(?:^|[\s([])(https?:\/\/\S+)/gi)) { const url = safeUrl(word.replace(/[.,;:!?)\]]+$/, "")); if (url) return url; }
  return null;
}
/** A link that opens in a new tab, or null when the address is not acceptable. */
export function externalLink(url, props, ...children) {
  const href = safeUrl(url);
  return href ? h("a", { ...props, href, target: "_blank", rel: "noopener noreferrer" }, ...children) : null;
}

/** What the browser remembers between visits. In private mode it may refuse: then nothing is remembered. */
export const memory = {
  get(key) { try { return localStorage.getItem("boardlings-" + key); } catch { return null; } },
  set(key, value) { try { localStorage.setItem("boardlings-" + key, value); } catch { /* see above */ } },
  drop(key) { try { localStorage.removeItem("boardlings-" + key); } catch { /* see above */ } },
};
export const plain = (s) => String(s ?? "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
export const byId = (id) => document.getElementById(id);

/** Puts `nodes` inside `parent` in order, moving only what is out of place. */
export function reconcile(parent, nodes) {
  // What leaves goes first. Otherwise all that comes after it would count as out of place, and moving a card takes the keyboard off it.
  const stay = new Set(nodes);
  for (const node of [...parent.childNodes]) if (!stay.has(node)) node.remove();
  let at = parent.firstChild;
  for (const node of nodes) { if (node === at) at = at.nextSibling; else parent.insertBefore(node, at); }
}
/** What makes an element still the same one after a redraw. A link to another address, or a button for another thing, is not. */
const same = (a, b) => a.nodeName === b.nodeName && (a.nodeType !== 1 || ["class", "href", "data-part", "data-space"].every((name) => a.getAttribute(name) === b.getAttribute(name)));
/** Makes `parent` show `nodes`, changing in place what is still there. A button replaced between press and release loses the click.
 *  What stays keeps its first listeners, so they must not depend on what was drawn. */
export function redraw(parent, ...nodes) {
  let at = parent.firstChild;
  for (const node of nodes) {
    let old = at;
    while (old && !same(old, node)) old = old.nextSibling;
    if (!old) { parent.insertBefore(node, at); continue; }
    while (at !== old) { const next = at.nextSibling; at.remove(); at = next; }
    at = old.nextSibling;
    if (old.nodeType !== 1) { if (old.data !== node.data) old.data = node.data; continue; }
    for (const { name } of [...old.attributes]) if (!node.hasAttribute(name)) old.removeAttribute(name);
    for (const { name, value } of node.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value);
    redraw(old, ...node.childNodes);
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next; }
}
