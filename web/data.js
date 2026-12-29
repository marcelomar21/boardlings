// The only file that talks to the server. The contract is docs/api.md.
//   load()                              the whole board
//   listen({ change, reload, status })  live events, with reconnection
//   ask(method, path, body)             reads and writes; rejects with a RequestError

export class RequestError extends Error {
  constructor(status, code, message) { super(message || code || "Request failed"); this.status = status; this.code = code || null; this.said = message || null; }
}

export class Source {
  constructor() { this.stream = null; this.seq = null; this.drops = 0; this.timer = null; this.turn = Promise.resolve(); this.reading = 0; this.held = []; this.open = null; this.reopen = null; this.leaving = null; this.resting = false; }

  async ask(method, path, body) {
    const read = method === "GET";
    let answer;
    try {
      answer = await fetch(path, {
        method, credentials: "same-origin", cache: "no-store", redirect: "error", signal: AbortSignal.timeout(30000),
        headers: read ? {} : { "X-Boardlings": "1", "Content-Type": "application/json" },
        body: read ? undefined : JSON.stringify(body || {}),
      });
    } catch { throw new RequestError(0); }
    let json = null;
    try { json = await answer.json(); } catch { /* empty body */ }
    if (!answer.ok) throw new RequestError(answer.status, json && json.error, json && json.message);
    return json;
  }

  /** One read at a time. Events that arrive meanwhile wait, and go in only if they are newer than the snapshot. */
  load() {
    this.reading++;
    const read = this.turn.then(async () => { const board = await this.ask("GET", "/api/board"); this.seq = board.seq; return board; });
    this.turn = read.catch(() => {}).then(() => { setTimeout(() => { if (!--this.reading) this.release(); }, 0); }); // after the page applies the snapshot
    return read;
  }
  release() { for (const event of this.held.splice(0)) if (!(event.seq <= this.seq)) this.deliver(event); }
  deliver(event) { if (event.seq != null) this.seq = event.seq; this.on.change(event); }

  /** One connection at a time. After a drop it waits 1, 2, 4… up to 30 s; the count resets after 20 s of steady line. */
  listen(on) {
    this.on = on;
    const open = this.open = () => {
      this.timer = null;
      const stream = (this.stream = new EventSource("/api/live?since=" + encodeURIComponent(this.seq ?? "")));
      let steady = null;
      const drop = () => { clearTimeout(steady); stream.close(); return this.stream === stream; };
      stream.onopen = () => { on.status("live"); steady = setTimeout(() => { this.drops = 0; }, 20000); };
      stream.addEventListener("change", (message) => {
        let event;
        try { event = JSON.parse(message.data); } catch { return; }
        if (!event || typeof event !== "object") return;
        if (this.reading) this.held.push(event); else this.deliver(event);
      });
      stream.addEventListener("reload", async () => {
        if (!drop()) return;
        try { await on.reload(); } catch { /* the next try reads again */ }
        if (this.stream === stream) again(); // from the new position
      });
      stream.onerror = async () => {
        const refused = stream.readyState === 2; // the server answered and said no: it may be the key
        if (!drop()) return;
        on.status("retry");
        if (refused) try { await this.ask("GET", "/api/board"); } catch (error) { if (error.status === 401) return on.status("locked"); }
        if (this.stream === stream) again();
      };
    };
    const again = () => {
      clearTimeout(this.timer);
      const limit = Math.min(30000, 1000 * 2 ** this.drops++);
      this.timer = setTimeout(open, limit * (0.75 + Math.random() * 0.25)); // tabs do not all come back at once
    };
    // Back online or back to this tab: no reason to sit out the rest of the wait.
    this.reopen = () => { if (this.timer) { clearTimeout(this.timer); open(); } };
    open();
  }
  hurry() { if (this.reopen) this.reopen(); }
  /** A hidden tab lets go of its line after a few seconds: a browser opens only six connections to one address, for all tabs. */
  hidden(hidden) {
    clearTimeout(this.leaving);
    if (hidden) { this.leaving = setTimeout(() => { if (this.reopen && !this.resting) { this.close(); this.resting = true; } }, 5000); return; }
    if (!this.resting) return this.hurry();
    this.resting = false;
    // After any read that is on its way, to ask for what came since that one.
    this.turn.then(() => { if (this.reopen && !this.resting && !this.stream && !this.timer) this.open(); });
  }
  close() { clearTimeout(this.timer); this.timer = null; if (this.stream) this.stream.close(); this.stream = null; }
  stop() { clearTimeout(this.leaving); this.reopen = null; this.close(); }
}
