// Looks at the made-up board the way a person would, and measures what the eye would judge: where a card is in each frame of a trip,
// where a piece starts from, what the keyboard is on, how tall a thing to press is. No program to build, no server but board.mjs.
//   node web-proof/board-check.mjs [part of a name]
// Each check prints what it measured. The run fails when one of them does not hold, or when the console complained.
import { launch, sleep } from "../tests-ui/browser.mjs";
import { start } from "./board.mjs";

const only = process.argv[2] || "";
const DESK = { width: 1440, height: 900, scale: 1 }, NARROW = { width: 1280, height: 800, scale: 1 }, PHONE = { width: 390, height: 844, scale: 2, touch: true };
const ready = (p) => p.until("the board", () => document.querySelector(".card") && !document.querySelector("#columns[data-opening]"));
const calm = async (p) => { await p.rest(); await sleep(150); };

// ---------- what runs inside the page ----------
/** Where each of `ids` is in every frame for `ms`, after pressing what `click` finds: [time, [left, top, lane, position] ...]. */
const trace = (p, ids, ms, click) => p.run((ids, ms, click) => new Promise((ok) => {
  const out = [], spot = (id) => { const el = document.querySelector('.card[data-id="' + id + '"]'); if (!el) return null; const r = el.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), el.closest(".column")?.dataset.column || null, getComputedStyle(el).position]; };
  const before = ids.map(spot);
  if (click) document.querySelector(click).click();
  const t0 = performance.now(), step = (now) => { out.push([Math.round(now - t0), ...ids.map(spot)]); if (now - t0 < ms) requestAnimationFrame(step); else ok({ before, frames: out }); };
  requestAnimationFrame(step);
}), ids, ms, click);
const CLICK = (selector) => selector;
/** The trip of one card out of a trace: when it left the place it had, the biggest step between two frames, and how far it ever went back. */
function trip(frames, at, from) {
  const spots = frames.map((f) => [f[0], f[at + 1]]).filter(([, s]) => s);
  const left = spots.find(([, s]) => Math.hypot(s[0] - from[0], s[1] - from[1]) > 3), last = spots[spots.length - 1][1];
  let jump = 0, back = 0, moved = 0;
  for (let i = 1; i < spots.length; i++) {
    const [a, b] = [spots[i - 1][1], spots[i][1]], d = Math.hypot(b[0] - a[0], b[1] - a[1]);
    jump = Math.max(jump, d);
    if (d > 0.5) moved++;
    // Going back: further from where it ends than it was a frame ago.
    back = Math.max(back, Math.hypot(b[0] - last[0], b[1] - last[1]) - Math.hypot(a[0] - last[0], a[1] - last[1]));
  }
  return { first: spots[0][1], leftAt: left ? left[0] : null, last, jump: Math.round(jump), back: Math.round(back), moved };
}
const near = (a, b, by = 2) => Math.abs(a[0] - b[0]) <= by && Math.abs(a[1] - b[1]) <= by;
const lum = (rgb) => { const [r, g, b] = rgb.match(/[\d.]+/g).slice(0, 3).map((v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const contrast = (a, b) => { const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x); return (hi + 0.05) / (lo + 0.05); };
const press = (p, type, at, more = {}) => p.cdp("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "left", clickCount: 1, ...more });
const middle = (p, selector) => p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return { x: r.left + Math.min(r.width / 2, 60), y: r.top + Math.min(r.height / 2, 22) }; }, selector);
/** An agent takes a card that nobody can see, below the window: where the card first shows, for how many frames it moves, where it ends. */
async function below(p, board, id, worker) {
  const was = await p.run((id) => { const el = document.querySelector('.card[data-id="' + id + '"]'); return el ? Math.round(el.getBoundingClientRect().top) : null; }, id), height = await p.run(() => innerHeight);
  const run = trace(p, [id], 2600, "");
  await sleep(120);
  board.tell((b) => b.take(id.slice(5), worker));
  const { frames } = await run, seen = frames.filter((f) => f[1] && f[1][3] === "fixed"), first = seen[0]?.[1], last = frames[frames.length - 1][1];
  const moved = seen.filter((f, i) => i && Math.hypot(f[1][0] - seen[i - 1][1][0], f[1][1] - seen[i - 1][1][1]) > 0.5).length;
  return [!!first && first[1] >= height - 130 && first[1] < height && moved > 15 && last[2] === "working",
    `card ${id}, ${was === null ? "not on the page" : "at top " + was}: first shows ${first ? height - first[1] : "?"} px above the lower edge of a ${height} px window, moves for ${moved} frames, ends in ${last?.[2]} at top ${last?.[1]}`];
}
const juniper = { id: "crew-juniper", name: "Juniper", kind: "claude", model: null, state: "working", step: "Reading the invoice format", progress: 6 };

// ---------- the checks: name, scene, page, what it does; it returns [holds, what it measured] ----------
const CHECKS = [
  ["01 approve all: each card leaves from its own place, one after the other", "normal", DESK, async (p) => {
    const ids = await p.run(() => [...document.querySelectorAll('.column[data-column="ready"] .card')].map((el) => el.dataset.id));
    const { before, frames } = await trace(p, ids, 2600, CLICK(".approve-all"));
    const trips = ids.map((_, i) => trip(frames, i, before[i]));
    const starts = trips.every((t, i) => near(t.first, before[i])), tops = before.map((s) => s[1]), apart = new Set(tops).size === ids.length;
    const gaps = trips.slice(1).map((t, i) => t.leftAt - trips[i].leftAt), staggered = gaps.every((g) => g >= 50 && g <= 160);
    const smooth = trips.every((t) => t.jump < 90 && t.back <= 6), there = trips.every((t) => t.last[2] === "done");
    return [ids.length >= 4 && starts && apart && staggered && smooth && there,
      `${ids.length} cards; first frame at the place it had: ${starts}; tops they left from ${tops.join(", ")}; left at ${trips.map((t) => t.leftAt).join(", ")} ms (gaps ${gaps.join(", ")}); biggest step in a frame ${Math.max(...trips.map((t) => t.jump))} px; went back at most ${Math.max(...trips.map((t) => t.back))} px; all in Shipped: ${there}`];
  }],
  ["02 approving a card that has just arrived takes it on a trip, and its piece goes home", "normal", DESK, async (p, board) => {
    board.tell((b) => b.ready("c-9", { result: "“cafe” finds “café” · 14 tests pass" }));
    await p.until("the card in Ready, still cheering", () => { const el = document.querySelector('.card[data-id="main/c-9"]'); return el?.dataset.column === "ready" && el.querySelector('[data-part="approve"]') && !el.previousElementSibling?.classList.contains("bl-slot") && el.hasAttribute("data-bl-worker"); });
    const busy = await p.run(() => document.querySelector('.card[data-id="main/c-9"]').hasAttribute("data-bl-moving"));
    const { before, frames } = await trace(p, ["main/c-9"], 2200, CLICK('.card[data-id="main/c-9"] [data-part="approve"]'));
    const t = trip(frames, 0, before[0]), far = Math.round(Math.hypot(t.last[0] - before[0][0], t.last[1] - before[0][1]));
    const flew = await p.run(() => !document.querySelector("#stage .bl")), home = await p.run(() => document.querySelector('[data-agent="main/crew-comet"] .ring').dataset.out);
    return [busy && near(t.first, before[0], 4) && t.jump < 90 && t.moved > 15 && t.last[2] === "done" && flew && home === "false",
      `in a gesture when pressed: ${busy}; first frame where it was: ${near(t.first, before[0], 4)}; ${far} px in ${t.moved} frames, biggest step ${t.jump} px; ends in ${t.last[2]}; the piece that flew home is gone from the stage: ${flew}; its place shows it again: ${home === "false"}`];
  }],
  ["03 the piece leaves from its own place, and the crew keeps its order", "normal", DESK, async (p, board) => {
    const order = () => p.run(() => [...document.querySelectorAll("#agent-list .agent")].map((el) => el.dataset.agent));
    const was = await order();
    board.tell((b) => b.take("c-4", juniper));
    // The first frame in which the piece is on the card: how far it is from its place in the crew, as the crew is drawn now.
    const gap = await p.within(4, "the piece on its way", () => {
      const piece = document.querySelector('.card[data-id="main/c-4"] .bl-seat .bl'), ring = document.querySelector('[data-agent="main/crew-juniper"] .ring');
      if (!piece || !ring) return null;
      const a = piece.getBoundingClientRect(), b = ring.getBoundingClientRect();
      return { far: Math.round(Math.hypot(a.left + a.width / 2 - b.left - b.width / 2, a.top + a.height / 2 - b.top - b.height / 2)), out: ring.dataset.out };
    });
    const during = await order();
    await calm(p);
    const after = await order(), same = (a, b) => a.join() === b.join();
    return [gap.far <= 14 && gap.out === "true" && same(was, during) && same(was, after),
      `the piece first shows ${gap.far} px from the middle of its own ring; order before, during, after: ${same(was, during) && same(was, after) ? "the same" : [was, during, after].map((x) => x.join(">")).join(" | ")}`];
  }],
  ["04 a card below the fold comes up from the edge of the window", "normal", { ...DESK, height: 380 }, async (p, board) => below(p, board, "main/c-4", juniper)],
  ["04 and so does one that the lane has not put on the page yet", "full", DESK, async (p, board) => below(p, board, "main/n-3", { id: "crew-idle-0", name: "Fern", kind: "claude", model: null, state: "working", step: "Reading what is there", progress: 3 })],
  ["05 who has just finished: the ring and the words say the same", "normal", DESK, async (p, board) => {
    board.tell((b) => b.ready("c-8", { result: "The test passes on any day" }));
    await sleep(500);
    const read = () => p.run(() => { const el = document.querySelector('[data-agent="main/crew-maple"]'); return [el.querySelector(".ring").dataset.ring, el.querySelector(".agent-state").textContent]; });
    const early = await read();
    await sleep(2500);
    const later = await read();
    return [early[0] === "idle" && early[1] === "Idle" && later[0] === "idle" && later[1] === "Idle", `0.5 s after: ring "${early[0]}", words "${early[1]}"; 3 s after: ring "${later[0]}", words "${later[1]}"`];
  }],
  ["06 a full crew: who works first, one line for who asks, and the list says that it goes on", "full", DESK, async (p) => {
    const crew = await p.run(() => {
      const box = document.getElementById("agent-list").getBoundingClientRect(), tiles = [...document.querySelectorAll("#agent-list .agent")], rings = tiles.map((el) => el.querySelector(".ring").dataset.ring);
      const shown = tiles.filter((el) => { const r = el.getBoundingClientRect(); return r.top + r.height / 2 < box.bottom; }).map((el) => el.querySelector(".ring").dataset.ring);
      const line = document.getElementById("crew-calls"), more = document.getElementById("crew-more"), list = document.getElementById("agent-list");
      return { all: tiles.length, shown: shown.length, working: shown.filter((x) => x === "known" || x === "unknown").length, firstAsk: rings.indexOf("ask"), lastWork: Math.max(rings.lastIndexOf("known"), rings.lastIndexOf("unknown")), line: line.hidden ? null : line.querySelector(".crew-calls-text").textContent, more: more.hidden ? null : more.textContent, fade: getComputedStyle(list).maskImage !== "none" };
    });
    await p.click("#crew-calls");
    await sleep(250);
    const on = await p.run(() => ({ pressed: document.getElementById("needs").getAttribute("aria-pressed"), cards: document.querySelectorAll(".column .card").length, needing: document.querySelectorAll(".column .card.needs").length, tiles: document.querySelectorAll("#agent-list .agent").length, asking: document.querySelectorAll("#agent-list .agent.alert").length }));
    return [crew.working >= 6 && crew.firstAsk > crew.lastWork && /^30 need you$/.test(crew.line) && /^\+\d+$/.test(crew.more || "") && crew.fade && on.pressed === "true" && on.cards === on.needing && on.tiles === on.asking && on.asking === 30,
      `${crew.all} agents; of the ${crew.shown} in sight ${crew.working} are at work; the last who works is place ${crew.lastWork + 1}, the first who asks place ${crew.firstAsk + 1}; line "${crew.line}"; further on "${crew.more}"; the edge fades: ${crew.fade}; pressed: filter ${on.pressed}, ${on.needing} of ${on.cards} cards need you, ${on.asking} of ${on.tiles} places ask`];
  }],
  ["07 what each one is doing is in sight", "normal", DESK, async (p, board) => {
    const rows = await p.run(() => [...document.querySelectorAll("#agent-list .agent")].map((el) => { const d = el.querySelector(".agent-doing"); return [el.querySelector(".agent-name").textContent, d.getClientRects().length ? d.textContent : "", d.scrollWidth > d.clientWidth + 1 || d.clientHeight > 20]; }));
    const said = rows.filter(([, doing]) => doing).length, maple = rows.find(([name]) => name === "Maple")?.[1];
    await p.cdp("Page.navigate", { url: board.url + "/proof/full" });
    await sleep(300);
    await ready(p);
    const at = await p.run(() => { const r = document.querySelector('#agent-list li.busy .agent').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
    const idle = await p.text("#crew-about");
    await press(p, "mouseMoved", at, { button: "none" });
    await sleep(150);
    const hover = await p.text("#crew-about");
    await press(p, "mouseMoved", { x: 700, y: 500 }, { button: "none" });
    await p.run(() => document.querySelectorAll("#agent-list .agent")[1].focus());
    await sleep(150);
    const focus = await p.text("#crew-about"), box = await p.run(() => { const el = document.getElementById("crew-about"); return [el.clientHeight, el.scrollHeight]; });
    return [said >= 5 && maple === "Comparing the two time zones" && /at work/.test(idle) && hover !== idle && hover.split(" · ").length >= 2 && focus !== idle && focus !== hover,
      `six agents: ${said} lines say what they do (Maple: "${maple}"); a long crew, nothing pointed at: "${idle}"; under the mouse: "${hover}"; with the keyboard: "${focus}"; the line is ${box[0]} px tall and holds ${box[1]} px`];
  }],
  ["08 the panel of a card in Ready says Ready, and approves; a conversation too", "normal", DESK, async (p) => {
    await p.click('.card[data-id="main/c-13"] .card-open');
    await p.until("the panel", () => document.querySelector("#drawer[open] #field-column"));
    const form = await p.run(() => { const s = document.getElementById("field-column"); return { now: s.selectedOptions[0].textContent, all: [...s.options].map((o) => o.textContent), approve: !!document.querySelector('#drawer [data-part="approve"]'), reopen: !!document.querySelector('#drawer [data-part="reopen"]') }; });
    await p.click('#drawer [data-part="approve"]');
    await p.until("the card in Shipped", () => document.querySelector('.card[data-id="main/c-13"]').dataset.column === "done" && !document.getElementById("drawer").open);
    await calm(p);
    await p.click('.card[data-id="main/t3-a2"] .card-open');
    await p.until("the panel of the conversation", () => document.querySelector("#drawer[open] .facts"));
    const talk = await p.run(() => { const dt = [...document.querySelectorAll("#drawer .facts dt")].find((x) => x.textContent === "Column"); return { column: dt?.nextElementSibling.textContent, approve: !!document.querySelector('#drawer [data-part="approve"]'), reopen: !!document.querySelector('#drawer [data-part="reopen"]') }; });
    await p.click('#drawer [data-part="approve"]');
    await p.until("the conversation in Shipped", () => document.querySelector('.card[data-id="main/t3-a2"]').dataset.column === "done");
    return [form.now === "Ready" && form.approve && form.reopen && form.all.join(" / ") === "To do / To do · Needs you / Working / Working · Waiting / Ready / Shipped" && talk.column === "Ready" && talk.approve && !talk.reopen,
      `own card: the field says "${form.now}", offers ${form.all.join(" / ")}; Approve ${form.approve}, Reopen ${form.reopen}; both went to Shipped from the panel; conversation: Column "${talk.column}", Approve ${talk.approve}, Reopen ${talk.reopen}`];
  }],
  ["09 Shipped counts and sorts by the approval", "normal", DESK, async (p) => {
    const read = () => p.run(() => ({ today: Number(document.querySelector('[data-stat="shipped"] .stat-n').textContent), first: document.querySelector('.column[data-column="done"] .card .card-open').textContent, hour: document.querySelector("#pulse-table tbody tr:last-child td")?.textContent }));
    const was = await read();
    await p.run(() => document.querySelector('.card[data-id="main/c-14"] [data-part="approve"]').click());
    await p.until("the chart again", (n) => document.querySelector("#pulse-table tbody tr:last-child td")?.textContent !== n, was.hour);
    await calm(p);
    const now = await read();
    return [was.first === "Order the ink" && now.first === "Nightly backup check" && now.today === was.today + 1 && Number(now.hour) === Number(was.hour) + 1,
      `on top before: "${was.first}", finished 28 hours ago and approved 25 minutes ago; after approving a card finished 52 minutes ago: on top "${now.first}"; Shipped today ${was.today} → ${now.today}; this hour in the chart ${was.hour} → ${now.hour}`];
  }],
  ["10 Ready refuses a drop and says why; a conversation is dragged out of it", "normal", DESK, async (p) => {
    const from = await middle(p, '.card[data-id="main/c-7"]'), over = await middle(p, '.column[data-column="ready"] .column-head');
    over.y += 300;
    await press(p, "mouseMoved", from, { button: "none" }); await press(p, "mousePressed", from);
    for (let i = 1; i <= 10; i++) await press(p, "mouseMoved", { x: from.x + ((over.x - from.x) * i) / 10, y: from.y + ((over.y - from.y) * i) / 10 }, { buttons: 1 });
    await sleep(120);
    const held = await p.run((x, y) => ({ cursor: getComputedStyle(document.elementFromPoint(x, y)).cursor, words: [...document.querySelectorAll("#stage .refusal")].filter((el) => !el.hidden).map((el) => el.textContent).join(), target: !!document.querySelector(".column.target") }), over.x, over.y);
    await press(p, "mouseReleased", over);
    await sleep(200);
    const after = await p.run(() => ({ lane: document.querySelector('.card[data-id="main/c-7"]').dataset.column, toast: [...document.querySelectorAll(".toast")].map((el) => el.textContent).join(), cursor: getComputedStyle(document.body).cursor }));
    const a = await middle(p, '.card[data-id="main/t3-a2"]'), b = await middle(p, '.column[data-column="done"] .column-head');
    b.y += 200;
    await p.drag(a, b);
    await p.until("the conversation in Shipped", () => document.querySelector('.card[data-id="main/t3-a2"]').dataset.column === "done");
    return [held.cursor === "not-allowed" && held.words === "Only finished work lands here." && !held.target && after.lane === "next" && after.toast.includes("Only finished work lands here.") && after.cursor !== "not-allowed",
      `over Ready: cursor "${held.cursor}", words "${held.words}", lane marked as a target: ${held.target}; dropped: the card stays in ${after.lane}, notice "${after.toast}"; the conversation dragged from Ready is in Shipped`];
  }],
  ["11 at 1280 no button is left in a corner below the links, and none covers one", "full", NARROW, async (p) => {
    const look = () => p.run(() => {
      const feet = [...document.querySelectorAll(".card .card-foot")].map((foot) => {
        const lane = foot.closest(".card").dataset.column, links = foot.querySelector(".card-links"), press = foot.querySelector(":scope > button");
        if (!press) return null;
        const f = foot.getBoundingClientRect(), b = press.getBoundingClientRect(), l = links.children.length ? links.getBoundingClientRect() : null;
        const over = [...links.children].some((link) => { const r = link.getBoundingClientRect(); return r.left < b.right - 1 && r.right > b.left + 1 && r.top < b.bottom - 1 && r.bottom > b.top + 1; });
        const below = !!l && b.top >= l.bottom - 1;
        return { lane, over, below, alone: below && b.width < f.width - 2, end: Math.round(f.right - b.right), low: Math.round(f.bottom - b.bottom) };
      }).filter(Boolean);
      return { ready: feet.filter((x) => x.lane === "ready").length, done: feet.filter((x) => x.lane === "done").length, alone: feet.filter((x) => x.alone).length, over: feet.filter((x) => x.over).length, wide: feet.filter((x) => x.below && !x.alone).length, off: feet.filter((x) => x.end > 1 || x.low > 1).length, reopenInReady: document.querySelectorAll('.column[data-column="ready"] [data-part="done"]').length };
    });
    const full = await look();
    return [full.ready >= 5 && full.done >= 5 && !full.alone && !full.over && !full.off && !full.reopenInReady,
      `${full.ready} cards in Ready and ${full.done} in Shipped with a button: ${full.over} over a link, ${full.alone} in a corner below their links, ${full.wide} as wide as the card below a link that leaves no room, ${full.off} away from the end of the line; ways back on a card in Ready: ${full.reopenInReady}`];
  }],
  ["12 with a card pressed, the ones in Ready and the ones that ask still say what is new", "normal", DESK, async (p, board) => {
    const at = await middle(p, '.card[data-id="main/c-6"]');
    await press(p, "mouseMoved", at, { button: "none" }); await press(p, "mousePressed", at);
    board.tell((b) => { b.set("c-12", { result: "Now on 5 pages" }); b.set("c-11", {}, { step: "Or “Options”?" }); });
    await sleep(400);
    const held = await p.run(() => [document.querySelector('.card[data-id="main/c-12"] .result').textContent, document.querySelector('.card[data-id="main/c-11"] .step').textContent]);
    await press(p, "mouseReleased", at);
    await sleep(300);
    await p.run(() => document.getElementById("drawer").close());
    return [held[0] === "Now on 5 pages" && held[1] === "Or “Options”?", `while pressed, the card in Ready says "${held[0]}" and the one that asks says "${held[1]}"`];
  }],
  ["13 the chart keeps what it had when the board does not answer; only 404 means no record", "normal", DESK, async (p, board) => {
    const look = () => p.run(() => ({ bars: document.querySelectorAll("#pulse-plot .pulse-bar").length, words: document.getElementById("pulse-none").hidden ? "" : document.getElementById("pulse-none").textContent }));
    const was = await look();
    board.knobs.pulse = 503;
    await p.run(() => document.querySelector('.card[data-id="main/c-13"] [data-part="approve"]').click()); // the page asks for the hours again
    await sleep(2600);
    const failed = await look();
    board.knobs.pulse = 404;
    await p.run(() => document.querySelector('.card[data-id="main/c-14"] [data-part="approve"]').click());
    await sleep(2600);
    const none = await look();
    board.knobs.pulse = 503;
    await p.cdp("Page.reload");
    await sleep(400);
    await ready(p);
    await p.until("the answer about the hours", () => !document.getElementById("pulse-none").hidden && document.getElementById("pulse-none").textContent);
    const fresh = await look();
    board.knobs.pulse = 0;
    return [was.bars > 5 && failed.bars === was.bars && !failed.words && !none.bars && none.words === "No record of these hours yet." && fresh.words === "These hours could not be read. Trying again.",
      `${was.bars} bars; after a 503: ${failed.bars} bars, words "${failed.words}"; after a 404: "${none.words}"; a page that never got them: "${fresh.words}"`, /503|404|Failed to load resource/];
  }],
  ["14 the four numbers fit a phone in Portuguese", "normal", { ...PHONE, language: "pt-BR" }, async (p) => {
    const names = await p.run(() => [...document.querySelectorAll(".stat-name")].map((el) => { const range = document.createRange(); range.selectNodeContents(el); const words = el.textContent.split(" "), lines = new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size; return [el.textContent, lines, lines > words.length]; }));
    return [names[1][0] === "Ativos" && names.every(([, , broken]) => !broken), names.map(([text, lines]) => `"${text}" on ${lines} line${lines > 1 ? "s" : ""}`).join(", ") + "; no word is cut"];
  }],
  ["14 the same number in English", "normal", PHONE, async (p) => { const name = await p.text('[data-stat="working"] .stat-name'); return [name === "At work", `"${name}", and the lane is still "Working"`]; }],
  ["15 on a phone, Needs you goes to the first lane that has something", "normal", PHONE, async (p) => {
    await p.click('.tab[data-view="ready"]');
    await sleep(150);
    await p.click("#needs");
    await sleep(250);
    const now = await p.run(() => ({ view: document.body.dataset.view, cards: [...document.querySelectorAll(".column .card")].filter((el) => el.getClientRects().length).length }));
    return [now.view === "next" && now.cards > 0, `from Ready, pressing Needs you shows the lane "${now.view}" with ${now.cards} cards`];
  }],
  ["16 after Approve all the keyboard is on Undo, and after Undo on the head of Ready", "normal", DESK, async (p) => {
    await p.run(() => { window.said = []; new MutationObserver(() => { const text = document.getElementById("say").textContent; if (text) window.said.push(text); }).observe(document.getElementById("say"), { childList: true, characterData: true, subtree: true }); });
    await p.run(() => document.querySelector(".approve-all").focus());
    await p.key("Enter");
    await sleep(300);
    const first = await p.run(() => ({ on: document.activeElement.textContent, inToast: !!document.activeElement.closest(".toast"), toasts: [...document.querySelectorAll(".toast")].map((el) => [el.getAttribute("role"), el.querySelector("span").textContent]) }));
    await calm(p);
    await sleep(9500); // longer than a notice lasts: with the keyboard on it, it stays
    const stays = await p.run(() => !!document.activeElement.closest(".toast"));
    await p.key("Enter");
    await sleep(300);
    const second = await p.run(() => ({ on: document.activeElement.id, toasts: [...document.querySelectorAll(".toast")].map((el) => el.querySelector("span").textContent), ready: document.querySelectorAll('.column[data-column="ready"] .card').length, said: window.said }));
    return [first.on === "Undo" && first.inToast && first.toasts.length === 1 && first.toasts[0][0] === "status" && stays && second.on === "head-ready" && second.ready === 4 && second.said.length === 0,
      `after Enter on Approve 4: the keyboard is on "${first.on}", one notice with role ${first.toasts[0]?.[0]}: "${first.toasts[0]?.[1]}"; 9.5 s later it is still there: ${stays}; after Enter on Undo: the keyboard is on #${second.on}, ${second.ready} cards in Ready, notice "${second.toasts.join()}"; sentences for each card: ${second.said.length}`];
  }],
  ["17 on a phone, what is pressed is 44 px", "normal", PHONE, async (p) => {
    const size = (selector) => p.run((s) => [...document.querySelectorAll(s)].filter((el) => el.getClientRects().length).map((el) => { const r = el.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; }), selector);
    const search = await size("#search"), resting = await size("#resting");
    await p.click('.tab[data-view="working"]'); await sleep(150);
    const links = await size(".card a.chip");
    await p.click('.tab[data-view="done"]'); await sleep(150);
    const back = await size('.card [data-part="done"]'), more = await size(".card a.chip");
    const ok = (list, wide) => list.length > 0 && list.every(([w, h]) => h >= 44 && (!wide || w >= 44));
    return [ok(search) && ok(resting) && ok(links) && ok(more) && ok(back, true),
      `search ${search[0]?.join("×")}; Resting ${resting[0]?.join("×")}; links in Working ${links.map((x) => x.join("×")).join(", ")}; in Shipped: links ${more.map((x) => x.join("×")).join(", ")}, ways back ${[...new Set(back.map((x) => x.join("×")))].join(", ")}`];
  }],
  ["17 the dashes of Waiting stand out in the light theme", "normal", DESK, async (p) => {
    const [stroke, ground] = await p.run(() => [getComputedStyle(document.querySelector('.ring[data-ring="waiting"] .ring-track')).stroke, getComputedStyle(document.getElementById("agents")).backgroundColor]);
    const ratio = contrast(stroke, ground);
    return [ratio >= 3, `${stroke} on ${ground}: ${ratio.toFixed(2)} to 1`];
  }],
  ["17 and in the dark theme", "normal", { ...DESK, dark: true }, async (p) => {
    const [stroke, ground] = await p.run(() => [getComputedStyle(document.querySelector('.ring[data-ring="waiting"] .ring-track')).stroke, getComputedStyle(document.getElementById("agents")).backgroundColor]);
    const ratio = contrast(stroke, ground);
    return [ratio >= 3, `${stroke} on ${ground}: ${ratio.toFixed(2)} to 1`];
  }],
  ["18 the place of a piece that is out is only its shape", "normal", DESK, async (p) => {
    const look = () => p.run(() => [...document.querySelectorAll("#agent-list .ring")].map((ring) => { const s = getComputedStyle(ring.querySelector(".bl")); return [ring.dataset.out, s.filter, Number(s.opacity)]; }));
    const light = await look();
    await p.click("#theme"); await sleep(1500);
    const dark = await look();
    const flat = (list, word) => list.filter(([out]) => out === "true").every(([, filter, opacity]) => filter.includes("brightness(0)") && filter.includes(word) && opacity <= 0.25);
    const whole = (list) => list.filter(([out]) => out === "false").every(([, filter, opacity]) => filter === "none" && opacity === 1);
    return [light.filter(([out]) => out === "true").length >= 4 && flat(light, "brightness") && flat(dark, "invert(1)") && whole(light),
      `${light.filter(([out]) => out === "true").length} pieces are out: filter "${light.find(([out]) => out === "true")[1]}" at ${light.find(([out]) => out === "true")[2]}, in the dark "${dark.find(([out]) => out === "true")[1]}" at ${dark.find(([out]) => out === "true")[2]}; who is at home keeps its colors: ${whole(light)}`];
  }],
  ["19 approve all of several spaces: they stay together, in the order they had, also after the answer", "full", DESK, async (p) => {
    const ids = await p.run(() => [...document.querySelectorAll('.column[data-column="ready"] .card')].map((el) => el.dataset.id));
    const { before, frames } = await trace(p, ids, 3800, CLICK(".approve-all"));
    const top = () => p.run((n) => [...document.querySelectorAll('.column[data-column="done"] .card')].slice(0, n).map((el) => el.dataset.id), ids.length);
    await calm(p);
    const seen = ids.map((id, i) => i).filter((i) => before[i][1] < 900), jump = Math.max(...seen.map((i) => trip(frames, i, before[i]).jump));
    const kept = (await top()).join() === ids.slice(0, (await top()).length).join();
    await p.go(await p.run(() => location.href)); await ready(p); await calm(p);
    const again = await top(), same = again.join() === ids.slice(0, again.length).join(), spaces = new Set(ids.map((id) => id.split("/")[0])).size;
    return [spaces === 3 && kept && same && jump < 90, `${ids.length} cards of ${spaces} spaces; on top of Shipped in the order of Ready: ${kept}, and after a reload: ${same}; biggest step in a frame ${jump} px`];
  }],
  ["20 a card whose new place is out of sight goes to that edge", "full", DESK, async (p) => {
    await p.run(() => scrollTo(0, 1000));
    await sleep(200);
    const id = await p.run(() => [...document.querySelectorAll('.column[data-column="ready"] .card')].find((el) => { const r = el.getBoundingClientRect(); return r.top > 150 && r.bottom < innerHeight; })?.dataset.id);
    const { frames } = await trace(p, [id], 1800, CLICK(`.card[data-id="${id}"] [data-part="approve"]`));
    const flying = frames.map((f) => f[1]).filter((s) => s && s[3] === "fixed"), left = flying.length ? flying[flying.length - 1][0] - flying[0][0] : 0;
    return [flying.length > 20 && left > 200, `${id} is on a trip for ${flying.length} frames and goes ${left} px to the right`];
  }],
  ["21 when an approval fails the keyboard is back on what was pressed", "normal", DESK, async (p, board) => {
    const said = [];
    for (const selector of ['.card[data-id="main/c-13"] [data-part="approve"]', ".approve-all"]) {
      board.knobs.approve = 503;
      await p.run((s) => { const el = document.querySelector(s); el.focus(); el.click(); }, selector);
      await p.until("the notice", () => document.querySelector(".toast.bad"));
      await sleep(150);
      said.push(await p.run((s) => document.activeElement === document.querySelector(s), selector));
      await calm(p);
    }
    return [said.every(Boolean), `one card: ${said[0]}; all of them: ${said[1]}`, /503/];
  }],
  ["22 on a phone, the line of the crew goes to the lane its agents are in", "t3", PHONE, async (p) => {
    const seen = [];
    for (const from of ["ready", "next"]) {
      await p.click(`.tab[data-view="${from}"]`); await sleep(150);
      await p.click("#crew-calls"); await sleep(250);
      seen.push(await p.run(() => document.body.dataset.view));
      await p.click("#crew-calls"); await sleep(150);
    }
    return [seen.every((x) => x === "working"), `from Ready it shows "${seen[0]}", from To do "${seen[1]}"`];
  }],
  ["with less motion, approving all still moves them, at once", "normal", { ...DESK, still: true }, async (p) => {
    await p.click(".approve-all");
    await sleep(200);
    const now = await p.run(() => ({ ready: document.querySelectorAll('.column[data-column="ready"] .card').length, moving: document.querySelectorAll("[data-bl-moving], .bl-slot").length, undo: !!document.querySelector(".toast button") }));
    return [now.ready === 0 && now.moving === 0 && now.undo, `0.2 s after: ${now.ready} cards in Ready, ${now.moving} on a trip, Undo there: ${now.undo}`];
  }],
];

const browser = await launch(), failed = [];
try {
  for (const [name, scene, how, check] of CHECKS.filter(([name]) => name.includes(only))) {
    const board = await start({ scene, story: false }), p = await browser.page(how);
    try {
      await p.go(board.url);
      await ready(p);
      await calm(p);
      const [holds, measured, expected] = await check(p, board);
      const said = p.problems.filter((x) => !(expected && expected.test(x)));
      console.log(`${holds && !said.length ? "ok  " : "FAIL"} ${name}\n     ${measured}${said.length ? "\n     console: " + said.join(" | ") : ""}`);
      if (!holds || said.length) failed.push(name);
    } catch (error) { console.log(`FAIL ${name}\n     ${error.message}`); failed.push(name); }
    finally { await p.close(); await board.close(); }
  }
} finally { await browser.close(); }
if (failed.length) { console.error(`\n${failed.length} did not hold.`); process.exit(1); }
