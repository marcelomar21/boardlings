// The last 24 hours, one hour at a time: what was shipped, as bars, and how many were at work, as a line with dots. The two differ by
// their shape, not only by their color. An hour that the board has no record of is left empty, never drawn as zero.
//   hours: [{ at, working, shipped }], the oldest first; `working` and `shipped` are null where there is no record
import { h, draw, byId } from "/util.js";
import { t, hour, clockTime } from "/strings.js";

const W = 240, H = 124, LEFT = 20, RIGHT = 6, TOP = 10, BASE = 92; // the drawing, in its own units
const state = { key: null, hours: [], at: -1 };

const known = (x) => typeof x === "number" && x >= 0;
/** What one hour says, in words: for the tip, for the keyboard and for the table. */
function told(slot) {
  const from = clockTime(slot.at), to = clockTime(Date.parse(slot.at) + 3600000), there = known(slot.working) || known(slot.shipped);
  return { when: t("pulseSpan", { from, to }), what: there ? [known(slot.shipped) && t("pulseShipped", { n: slot.shipped }), known(slot.working) && t("pulseWorking", { n: slot.working })].filter(Boolean).join(" · ") : t("pulseGap") };
}

function point(at) {
  const box = byId("pulse-plot"), tip = byId("pulse-tip"), art = box.querySelector("svg");
  state.at = at;
  for (const band of art.querySelectorAll(".pulse-hit")) band.classList.toggle("on", Number(band.dataset.at) === at);
  tip.hidden = at < 0;
  if (at < 0) return;
  const { when, what } = told(state.hours[at]), n = state.hours.length, slot = (W - LEFT - RIGHT) / n, middle = (LEFT + slot * (at + 0.5)) / W;
  tip.replaceChildren(h("strong", { text: when }), h("span", { text: what }));
  // The tip stays inside the drawing: near an edge it leans to the other side.
  tip.dataset.side = middle < 0.3 ? "start" : middle > 0.7 ? "end" : "middle";
  tip.style.setProperty("--at", (middle * 100).toFixed(2) + "%");
  byId("pulse-said").textContent = when + ": " + what;
}

function art(hours, top) {
  const n = hours.length, slot = (W - LEFT - RIGHT) / n, y = (v) => BASE - (v / top) * (BASE - TOP), x = (i) => LEFT + slot * i;
  const parts = [];
  // Three lines to read heights by: none, half and the most.
  for (const v of top > 1 ? [0, top / 2, top] : [0, top]) {
    parts.push(draw("path", { class: "pulse-grid", d: `M${LEFT} ${y(v).toFixed(1)}H${W - RIGHT}` }));
    if (Number.isInteger(v)) { const label = draw("text", { class: "pulse-label", x: LEFT - 5, y: (y(v) + 3.2).toFixed(1), "text-anchor": "end" }); label.textContent = String(v); parts.push(label); }
  }
  let line = "", pen = false;
  const dots = [];
  hours.forEach((slotOf, i) => {
    const left = x(i) + slot * 0.16, wide = slot * 0.68;
    // The floor is drawn only under an hour with a record, so a gap is seen as a gap.
    if (known(slotOf.shipped) || known(slotOf.working)) parts.push(draw("path", { class: "pulse-floor", d: `M${x(i).toFixed(1)} ${BASE}h${slot.toFixed(1)}` }));
    if (known(slotOf.shipped) && slotOf.shipped > 0) parts.push(draw("rect", { class: "pulse-bar", x: left.toFixed(1), y: y(slotOf.shipped).toFixed(1), width: wide.toFixed(1), height: (BASE - y(slotOf.shipped)).toFixed(1), rx: 1.2 }));
    if (known(slotOf.working)) {
      const cx = (x(i) + slot / 2).toFixed(1), cy = y(slotOf.working).toFixed(1);
      line += (pen ? "L" : "M") + cx + " " + cy;
      pen = true;
      dots.push(draw("circle", { class: "pulse-dot", cx, cy, r: 1.9 }));
    } else pen = false;
  });
  if (line) parts.push(draw("path", { class: "pulse-line", d: line }));
  parts.push(...dots);
  // The hours along the bottom, every six, and "now" at the end.
  for (let i = 0; i < n; i += 6) { const label = draw("text", { class: "pulse-label", x: (x(i) + slot / 2).toFixed(1), y: BASE + 14, "text-anchor": i ? "middle" : "start" }); label.textContent = hour(hours[i].at); if (!i) label.setAttribute("x", LEFT); parts.push(label); }
  const last = draw("text", { class: "pulse-label", x: W - RIGHT, y: BASE + 14, "text-anchor": "end" });
  last.textContent = t("pulseNow");
  parts.push(last);
  hours.forEach((_, i) => parts.push(draw("rect", { class: "pulse-hit", "data-at": i, x: x(i).toFixed(1), y: 0, width: slot.toFixed(1), height: BASE + 2 })));
  return draw("svg", { class: "pulse-art", viewBox: `0 0 ${W} ${H}`, "aria-hidden": "true", focusable: "false" }, ...parts);
}

/** The same numbers for whoever does not see the drawing. */
function table(hours) {
  const cell = (x) => (known(x) ? String(x) : t("pulseGap"));
  return h("table", { class: "sr" }, h("caption", { text: t("pulseHead") }),
    h("thead", {}, h("tr", {}, h("th", { scope: "col", text: t("pulseHour") }), h("th", { scope: "col", text: t("stat_shipped") }), h("th", { scope: "col", text: t("stat_working") }))),
    h("tbody", {}, ...hours.map((slot) => h("tr", {}, h("th", { scope: "row", text: told(slot).when }), h("td", { text: cell(slot.shipped) }), h("td", { text: cell(slot.working) })))));
}

const swatch = (kind) => draw("svg", { class: "pulse-swatch", viewBox: "0 0 18 10", "aria-hidden": "true", focusable: "false" },
  ...(kind === "bar" ? [draw("rect", { class: "pulse-bar", x: 5, y: 1, width: 8, height: 9, rx: 1.2 })] : [draw("path", { class: "pulse-line", d: "M1 5H17" }), draw("circle", { class: "pulse-dot", cx: 9, cy: 5, r: 2.2 })]));

/** Draws the last 24 hours in `el`. `hours` undefined: nobody answered yet. Null, or without a single record: there is nothing to
 *  draw. False: the board could not be asked, and there was nothing from before to keep. */
export function drawPulse(el, hours, now) {
  const list = Array.isArray(hours) ? hours.filter((x) => x && !Number.isNaN(Date.parse(x.at))).slice(-24) : [], some = list.some((x) => known(x.working) || known(x.shipped));
  const key = hours === undefined ? "wait" : hours === false ? "failed" : JSON.stringify([list, new Date(now).getHours()]);
  if (state.key === key) return;
  state.key = key;
  state.hours = list;
  if (!el.children.length) {
    el.append(h("div", { class: "pulse-top" }, h("h2", { id: "pulse-head", text: t("pulseHead") }),
      h("ul", { class: "pulse-key" }, h("li", {}, swatch("bar"), h("span", { text: t("pulseKeyShipped") })), h("li", {}, swatch("line"), h("span", { text: t("pulseKeyWorking") })))),
      h("p", { class: "quiet", id: "pulse-none", hidden: true }),
      h("div", { class: "pulse-plot", id: "pulse-plot", tabindex: "0", role: "img" }, h("p", { class: "pulse-tip", id: "pulse-tip", hidden: true })),
      h("div", { id: "pulse-table" }), h("p", { class: "sr", id: "pulse-said", "aria-live": "polite" }));
    const plot = byId("pulse-plot");
    plot.addEventListener("pointermove", (event) => { const hit = event.target.closest?.(".pulse-hit"); if (hit) point(Number(hit.dataset.at)); });
    plot.addEventListener("pointerleave", () => { if (document.activeElement !== plot) point(-1); });
    plot.addEventListener("focus", () => { if (state.at < 0 && state.hours.length) point(state.hours.length - 1); });
    plot.addEventListener("blur", () => point(-1));
    plot.addEventListener("keydown", (event) => {
      const last = state.hours.length - 1, to = { ArrowLeft: state.at - 1, ArrowRight: state.at + 1, Home: 0, End: last }[event.key];
      if (to === undefined || last < 0) return;
      event.preventDefault();
      point(Math.min(last, Math.max(0, to)));
    });
  }
  const plot = byId("pulse-plot"), none = byId("pulse-none");
  plot.hidden = !some;
  none.hidden = some;
  el.querySelector(".pulse-key").hidden = !some;
  none.textContent = hours === undefined ? "" : t(hours === false ? "pulseFailed" : "pulseNone");
  plot.querySelector("svg")?.remove();
  byId("pulse-table").replaceChildren();
  if (!some) return;
  const top = Math.max(1, ...list.flatMap((x) => [x.working, x.shipped]).filter(known));
  plot.prepend(art(list, top % 2 && top > 1 ? top + 1 : top));
  plot.setAttribute("aria-label", t("pulseSum", { shipped: list.reduce((sum, x) => sum + (known(x.shipped) ? x.shipped : 0), 0), working: Math.max(0, ...list.map((x) => x.working).filter(known)) }));
  byId("pulse-table").replaceChildren(table(list));
  point(Math.min(state.at, list.length - 1));
}
