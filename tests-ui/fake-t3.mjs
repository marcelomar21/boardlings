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
export async function fakeT3(threads = []) {
  // `machines`: { id, label, threads, projects, up, expiresAt }. Their ids may repeat those of this one, as in the real one.
  const t3 = { threads, machines: [], up: true, tokens: new Set(), revoked: 0, calls: new Set() }, codes = new Map();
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
        return json(200, { access_token: token, token_type: "Bearer", expires_in: 2592000, scope: SCOPE });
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
        const list = machine ? machine.threads : t3.threads, projects = machine ? machine.projects : { p1: "corner-shop", p2: "print-room" };
        const data = {
          t3_thread_list: () => ({ projectId: null, currentThreadId: null, threads: list, nextCursor: null, total: list.length }),
          t3_project_list: () => ({ projects: Object.entries(projects).map(([id, title]) => ({ id, title })), nextCursor: null }),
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
