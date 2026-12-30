// A made-up T3 Code, only what Boardlings uses of it: discovery, sign-in, revocation, the list of conversations and the linked machines.
// The tests never look for the real one.
import { createHash, randomBytes } from "node:crypto";
import { createServer } from "node:http";

const SCOPE = "orchestration:read";
// What T3 Code always says next to the linked machines, whatever they are.
const NOT_LISTED = "This machine, \"Workshop\", is left out: you are already running on it. Any other machine not listed is not linked yet: call t3_environment_link with a hint from the user's words.";
function link({ id, label, up, expiresAt }) {
  const until = expiresAt || new Date(Date.now() + 30 * 864e5).toISOString(), status = Date.parse(until) <= Date.now() ? "expired" : up === false ? "unreachable" : "reachable";
  return { environmentId: id, label, status, access: "read-only", expiresAt: until, lastError: status === "reachable" ? null : "It did not answer." };
}
export function thread(id, title, status, more = {}) {
  const now = new Date().toISOString();
  return {
    threadId: id, projectId: "p1", title, status, link: "http://127.0.0.1:3773/t/" + id, providerInstanceId: "workshop", model: "model-x", settled: false, settledAt: null,
    createdBy: "user", creationSource: "web", latestRunId: null, runtimeMode: "full-access", interactionMode: "default", snoozed: false, snoozedUntil: null, itemCount: 1,
    pendingBackgroundTasks: [], waitingForInput: false, parentThreadId: null, relationshipToParent: null, linkedPullRequest: null, pullRequests: [],
    createdAt: new Date(Date.now() - 36e5).toISOString(), updatedAt: now, ...more,
  };
}
/** As many conversations as a busy T3 Code has: several accounts, each with its nickname in the id, long titles and several projects. */
export const NICKNAMES = ["corner_desk", "night_shift_with_a_rather_long_nickname", "second_seat"];
export const PROJECTS = [{ id: "p1", title: "corner-shop" }, { id: "p2", title: "print-room" }, { id: "p3", title: "the-very-long-name-of-a-project-that-never-seems-to-end-2026" }, { id: "p4", title: "Field guide" }, { id: "p5", title: "seed_catalogue_with_underscores_everywhere" }];
export function busy(count = 100) {
  const who = [["claudeAgent", "claude-opus-5-6"], ["claudeAgent", "claude-sonnet-5-6"], ["codex", "gpt-5.1-codex-max"], ["opencode", "a-provider/some-model-with-a-long-name-and-no-readable-form-2026-12"], ["someNewAgent", "model-x"], ["cursor", "claude-opus-5-6"], ["claudeAgent", "claude-opus-5-6"]];
  const what = [
    "Make the importer resume after a crash", "Rename the settings page?", "Speed up the product list when there are thousands of products and the network is slow, without changing how the filters look",
    "Fix src/components/checkout/PaymentMethodSelectorWithInstallmentsAndGiftCards.test.tsx", "Nightly backup check", "Averylongtitlewithoutasinglespacethatcannotbreakanywhereunlessthepagebreaksitbyforce".repeat(2), "Tidy", "Écrire les notes de la version 2.4 — résumé, captures d'écran et remerciements",
  ];
  const state = [["running"], ["running", { waitingForInput: true }], ["waiting", { pendingBackgroundTasks: [{ taskId: "a" }] }], ["completed"], ["running"], ["failed"], ["completed", { settled: true, settledAt: new Date().toISOString() }], ["running"], ["waiting"]];
  return Array.from({ length: count }, (_, i) => {
    const [kind, model] = who[i % who.length], [status, more] = state[i % state.length];
    const pulls = i % 4 ? [] : ["open", "merged", "closed"].map((state, n) => ({ url: `https://example.com/corner-shop/pull/${1000 + i * 3 + n}`, state }));
    return thread("busy-" + i, `${what[i % what.length]} (${i + 1})`, status, { providerInstanceId: i % 5 ? `${kind}_${NICKNAMES[i % NICKNAMES.length]}` : kind, model, projectId: PROJECTS[i % PROJECTS.length].id, pullRequests: pulls, ...more });
  });
}
/** The person approves on the page of T3 Code. */
export async function approve(b) {
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => new Promise((ok) => setTimeout(ok, 50)));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
}
export async function fakeT3(threads = []) {
  // `machines`: { id, label, threads, projects, up, expiresAt }. Their ids may repeat those of this one, as in the real one.
  const t3 = { threads, machines: [], projects: PROJECTS.slice(0, 2), scope: SCOPE, up: true, tokens: new Set(), revoked: 0, calls: new Set() }, codes = new Map();
  let session = 0;
  const server = createServer(async (req, res) => {
    let body = "";
    for await (const part of req) body += part;
    const here = "http://" + req.headers.host, url = new URL(req.url, here);
    const json = (status, value, headers = {}) => { res.writeHead(status, { "content-type": "application/json", ...headers }); res.end(value === undefined ? "" : JSON.stringify(value)); };
    if (!t3.up) return json(502, {});
    const form = () => Object.fromEntries(new URLSearchParams(body));
    switch (url.pathname) {
      case "/.well-known/oauth-protected-resource": return json(200, { resource: here + "/mcp", resource_name: "T3 Code" });
      case "/.well-known/oauth-authorization-server": return json(200, {
        issuer: here, authorization_endpoint: here + "/oauth/authorize", token_endpoint: here + "/oauth/token", registration_endpoint: here + "/oauth/register",
        revocation_endpoint: here + "/oauth/revoke", code_challenge_methods_supported: ["S256"],
      });
      case "/oauth/register": return json(201, { client_id: "client-1" });
      case "/oauth/authorize": { // the approval page, with one link
        const q = url.searchParams, code = randomBytes(12).toString("hex"), back = new URL(q.get("redirect_uri"));
        codes.set(code, q.get("code_challenge"));
        for (const [k, v] of [["code", code], ["state", q.get("state")], ["iss", here]]) back.searchParams.set(k, v);
        res.writeHead(200, { "content-type": "text/html" });
        return res.end(`<!doctype html><title>Approve</title><h1>Allow Boardlings?</h1><p>Read only</p><a id="approve" href="${back.href.replace(/&/g, "&amp;")}">Approve</a>`);
      }
      case "/oauth/token": {
        const f = form();
        if (codes.get(f.code) !== createHash("sha256").update(f.code_verifier || "").digest("base64url")) return json(400, { error: "invalid_grant" });
        codes.delete(f.code);
        const token = "made-up." + randomBytes(8).toString("hex");
        t3.tokens.add(token);
        return json(200, { access_token: token, token_type: "Bearer", expires_in: 2592000, scope: t3.scope });
      }
      case "/oauth/revoke": t3.tokens.delete(form().token); t3.revoked++; return json(200);
      case "/mcp": {
        if (!t3.tokens.has((req.headers.authorization || "").replace("Bearer ", ""))) return json(401);
        const m = JSON.parse(body), reply = (result, headers) => json(200, { jsonrpc: "2.0", id: m.id, result }, headers);
        if (m.method === "initialize") return reply({ protocolVersion: "2025-06-18", capabilities: {} }, { "mcp-session-id": "session-" + ++session });
        if (m.id === undefined) return json(202);
        const tool = m.params?.name;
        t3.calls.add(tool);
        const far = m.params?.arguments?.environmentId, machine = t3.machines.find((x) => x.id === far);
        if (far && !(machine && machine.up !== false)) return reply({ content: [{ type: "text", text: "This machine does not answer." }], isError: true });
        const list = machine ? machine.threads : t3.threads, projects = machine ? Object.entries(machine.projects).map(([id, title]) => ({ id, title })) : t3.projects;
        const data = {
          t3_thread_list: () => ({ projectId: null, currentThreadId: null, threads: list, nextCursor: null, total: list.length }),
          t3_project_list: () => ({ projects, nextCursor: null }),
          t3_environment_links: () => ({ environmentId: "made-up-near", links: t3.machines.map(link), notListed: NOT_LISTED }),
        }[tool]();
        return reply({ content: [{ type: "text", text: JSON.stringify(data) }], structuredContent: data, isError: false });
      }
      default: return json(404, {});
    }
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  t3.origin = "http://127.0.0.1:" + server.address().port;
  t3.close = () => { server.closeAllConnections(); return new Promise((ok) => server.close(ok)); };
  return t3;
}
/** A hundred conversations as they pile up: most of them stopped, and nobody closed them. The first to stop is the last in the list. */
export function piled() {
  const what = ["Compare two ways to cache the product list", "Why does the nightly backup skip a folder?", "Draft the notes for the next version", "Try the new date picker", "Check the colors of the invoice", "Find out who still uses the old export"];
  const ago = (minutes) => new Date(Date.now() - minutes * 6e4).toISOString();
  const of = (name, count, status, more = () => ({})) => Array.from({ length: count }, (_, i) => thread(`${name}-${i}`, `${what[i % what.length]} (${name} ${i + 1})`, status, { projectId: PROJECTS[i % 2].id, providerInstanceId: i % 2 ? "codex" : "claudeAgent", ...more(i) }));
  return [
    ...of("rest", 60, "completed", (i) => ({ updatedAt: ago(5 + i * i * 20) })), // from minutes to weeks ago
    ...of("snoozed", 3, "failed", () => ({ snoozed: true, snoozedUntil: ago(-600), updatedAt: ago(90_000) })),
    ...of("settled", 15, "completed", (i) => ({ settled: true, settledAt: ago(10 + i * 30) })),
    ...of("run", 8, "running"), ...of("ask", 5, "running", () => ({ waitingForInput: true })), ...of("fail", 4, "failed"),
    ...of("back", 5, "waiting", () => ({ pendingBackgroundTasks: [{ taskId: "a" }] })),
  ].sort((a, b) => (a.threadId + a.title).length - (b.threadId + b.title).length); // in no order that helps
}
