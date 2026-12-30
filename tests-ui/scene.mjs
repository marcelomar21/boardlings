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
export const column = (p, title) => p.run((x) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column ?? null, title);
export const lands = (p, title, where) => p.until(`"${title}" in ${where}`, (x, col) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column === col, title, where);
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
