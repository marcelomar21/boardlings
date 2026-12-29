// The live line does not hammer the program when it drops. The clock and the network are made up: no connection is opened.
import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { Source } from "../web/data.js";

let opened, act, answer;
globalThis.EventSource = class {
  constructor(url) { this.url = url; this.readyState = 0; this.on = {}; opened.push(this); setTimeout(() => this.readyState !== 2 && act(this), 5); }
  addEventListener(name, fn) { this.on[name] = fn; }
  close() { this.readyState = 2; }
};
globalThis.fetch = async () => ({ ok: answer === 200, status: answer, json: async () => ({ seq: { main: 7 } }) });
const pass = async (seconds) => { for (let i = 0; i < seconds * 20; i++) { mock.timers.tick(50); for (let k = 0; k < 6; k++) await Promise.resolve(); } };
function scene(what, status = 200) {
  mock.timers.enable({ apis: ["setTimeout"] });
  opened = []; act = what; answer = status;
  const lines = [], s = new Source();
  s.listen({ change() {}, reload: () => s.load(), status: (x) => lines.push(x) });
  return { s, lines };
}
const end = (s) => { s.stop(); mock.timers.reset(); };
const falls = (c) => { c.readyState = 0; c.onerror(); }, refuses = (c) => { c.readyState = 2; c.onerror(); }, opens = (c) => { c.readyState = 1; c.onopen(); };

for (const [name, what, status] of [
  ["the program is off", falls, 200], ["the program is busy", refuses, 503], ["it opens and falls at once", (c) => { opens(c); falls(c); }, 200], ["it asks for a reload every time", (c) => { opens(c); c.on.reload(); }, 200],
]) test(name + ": at most 31 tries in ten minutes, one at a time", async () => {
  const { s } = scene(what, status);
  await pass(600);
  assert.ok(opened.length >= 15 && opened.length <= 31, String(opened.length));
  assert.ok(opened.filter((c) => c.readyState !== 2).length <= 1);
  const n = opened.length;
  s.stop(); await pass(60);
  assert.equal(opened.length, n, "stopped means stopped");
  end(s);
});
test("after a steady line it comes back fast, and coming back online does not wait", async () => {
  const { s } = scene(falls);
  await pass(120); act = opens; s.hurry(); await pass(30);
  const n = opened.length;
  falls(opened[n - 1]); await pass(1.2);
  assert.equal(opened.length, n + 1);
  end(s);
});
test("without access it stops trying", async () => {
  const { s, lines } = scene(refuses, 401);
  await pass(120);
  assert.equal(opened.length, 1);
  assert.equal(lines.at(-1), "locked");
  end(s);
});
test("a hidden tab lets go of its line, and comes back from where it was", async () => {
  const { s } = scene(opens);
  await pass(1);
  opened[0].on.change({ data: JSON.stringify({ seq: 41, space: "main" }) });
  s.hidden(true); await pass(2); s.hidden(false); await pass(10);
  assert.deepEqual([opened.length, opened[0].readyState], [1, 1], "a quick look at another tab changes nothing");
  s.hidden(true); await pass(6);
  assert.equal(opened[0].readyState, 2);
  s.hurry(); await pass(120);
  assert.equal(opened.length, 1, "nothing is opened while it is hidden");
  s.hidden(false); await pass(1);
  assert.deepEqual([opened.length, opened[1].url, opened[1].readyState], [2, "/api/live?space=all&since=" + encodeURIComponent("main:41"), 1]);
  s.hidden(true); await pass(6); s.stop(); s.hidden(false); await pass(60);
  assert.equal(opened.length, 2, "stopped means stopped");
  end(s);
});
test("what arrives during a read goes in after it, and only if newer", async () => {
  const seen = [], pending = [], before = globalThis.fetch, pause = () => new Promise((ok) => setTimeout(ok, 5));
  globalThis.fetch = () => new Promise((ok) => pending.push((seq) => ok({ ok: true, status: 200, json: async () => ({ seq: { main: seq } }) })));
  opened = []; act = () => {};
  const s = new Source(), read = () => s.load().then((b) => seen.push("board " + b.seq.main));
  s.listen({ change: (e) => seen.push(e.seq), reload() {}, status() {} });
  const send = (seq) => opened[0].on.change({ data: JSON.stringify({ seq, space: "main" }) });
  send(1);
  const a = read(), b = read(); await pause();
  assert.equal(pending.length, 1, "one read at a time");
  send(2); send(3);
  pending[0](1); await a; await pause();
  pending[1](2); await b; await pause();
  assert.deepEqual(seen, [1, "board 1", "board 2", 3]);
  s.stop(); globalThis.fetch = before;
});
