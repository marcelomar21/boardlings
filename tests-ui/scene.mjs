// What the tests of the cards share: a board with a page on it, and how to look at both.
import assert from "node:assert/strict";
import { board } from "./board.mjs";

export const PHONE = { width: 390, height: 844, touch: true };
/** An empty board with a page open on it, both gone when the test ends. */
export const scenes = (browser) => async (t, { page: how, ...setup } = {}) => {
  const b = await board({ demo: false, ...setup }), p = await browser().page(how);
  t.after(async () => { await p.close(); await b.close(); assert.deepEqual(p.problems, [], "the console is clean"); });
  await open(b, p);
  return { b, p };
};
export async function open(b, p) {
  await p.go(b.url);
  await p.until("live", () => document.querySelector(".column") && document.getElementById("live").dataset.line === "live");
}
export const closed = (p) => p.until("the panel closes", () => !document.getElementById("drawer").open);
/** The page has four lanes: To do, Working, Ready and Shipped. What the board calls `you` and `waiting` is said on the card:
 *  a flag, at the top of To do, or in Working when an agent asks; and in Working, the line of what the card waits for. */
export const YOU = '.column[data-column="next"] .card:has(.flag)';
export const WAITING = '.column[data-column="working"] .card:has(.reason[data-reason="waiting"], .reason[data-reason="unknown"])';
/** To do, from the top: every card in it. */
export const todo = (p) => p.run(() => [...document.querySelectorAll('.column[data-column="next"] .card h3')].map((e) => e.textContent));
/** What needs the person in To do, from the top. At rest these are the first of the lane; while a card is in use nothing changes place, so one that stopped needing the person may still be among them. */
export const mine = (p) => p.run((mine) => [...document.querySelectorAll(mine)].map((c) => c.querySelector("h3").textContent), YOU);
/** Where a card shows, in the words of the board: `you` and `waiting` are a lane and what the card says there, the others are the lane. */
const shown = (x) => {
  const card = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x);
  if (!card) return null;
  const lane = card.closest(".column").dataset.column, flag = !!card.querySelector(".flag"), waits = !!card.querySelector('.reason[data-reason="waiting"], .reason[data-reason="unknown"]');
  if (flag) return lane === "next" || lane === "working" ? "you" : "a flag in " + lane;
  if (waits) return lane === "working" ? "waiting" : "waits in " + lane;
  return lane;
};
export const column = (p, title) => p.run(shown, title);
/** The lane alone: next, working, ready or done. */
export const lane = (p, title) => p.run((x) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column ?? null, title);
export async function lands(p, title, where) {
  for (let i = 0, seen; ; i++) {
    if ((seen = await column(p, title)) === where) return;
    assert.ok(i < 200, `"${title}" in ${where}: it is in ${seen}`);
    await new Promise((ok) => setTimeout(ok, 50));
  }
}
export const marks = (p) => p.run(() => [...document.querySelectorAll(".mark")].filter((m) => m.getClientRects().length).map((m) => m.dataset.ask + ": " + m.innerText.trim()));
export const go = (p) => p.text(".drawer .button.strong");
/** Nothing sticks out, and everything a finger reaches is big enough. */
export const fits = (p) => p.run(() => {
  const d = document.getElementById("drawer"), out = [];
  if (d.scrollWidth > d.clientWidth || document.documentElement.scrollWidth > innerWidth) out.push("spills sideways");
  for (const e of d.querySelectorAll("button, a, input, select, textarea, summary, .choice, .check")) { const r = e.getBoundingClientRect(); if (r.width && r.height < 36 && !e.matches('[type="radio"], [type="checkbox"]')) out.push(`${e.tagName} ${e.id} ${e.className}: ${r.height}`); }
  return out;
});
/** An agent, as it talks to the board over MCP. */
export function mcp(b, name) {
  const key = b.command(["key", "new", name]);
  return async (tool, args = {}) => {
    const r = await fetch(b.url + "/mcp", { method: "POST", headers: { Authorization: "Bearer " + key, "Content-Type": "application/json" }, body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: tool, arguments: args } }) });
    const { result } = await r.json();
    assert.ok(result && !result.isError, JSON.stringify(result));
    return result.structuredContent;
  };
}
