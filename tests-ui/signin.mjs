// What a board with --sign-in needs around it: a made-up account provider, and an https proxy like the one of a server.
import { spawnSync } from "node:child_process";
import { createHash, createSign, generateKeyPairSync, randomBytes } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer, request } from "node:http";
import { createServer as createSecure } from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { board } from "./board.mjs";

const listen = (server) => new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server.address().port)));
const shut = (server) => { server.closeAllConnections(); return new Promise((ok) => server.close(ok)); };
const encode = (value) => Buffer.from(typeof value === "string" ? value : JSON.stringify(value)).toString("base64url");

/** Shows a page with one link for each account, as if the person had several. */
export async function fakeProvider(accounts) {
  const { privateKey, publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048 }), codes = new Map(), provider = { up: true, asked: [], renewed: new Set(), names: {} }; // `renewed`: addresses that belong to another account now
  const server = createServer(async (req, res) => {
    let body = "";
    for await (const part of req) body += part;
    const here = "http://" + req.headers.host, url = new URL(req.url, here), json = (status, value) => { res.writeHead(status, { "content-type": "application/json" }); res.end(JSON.stringify(value)); };
    if (!provider.up) return json(502, {});
    switch (url.pathname) {
      case "/.well-known/openid-configuration": return json(200, { issuer: here, authorization_endpoint: here + "/authorize", token_endpoint: here + "/token", jwks_uri: here + "/keys" });
      case "/keys": return json(200, { keys: [{ ...publicKey.export({ format: "jwk" }), kid: "key-1", use: "sig", alg: "RS256" }] });
      case "/authorize": {
        const q = Object.fromEntries(url.searchParams);
        provider.asked.push(q);
        const link = (email) => {
          const code = randomBytes(12).toString("hex"), back = new URL(q.redirect_uri);
          codes.set(code, { ...q, email });
          back.searchParams.set("code", code);
          back.searchParams.set("state", q.state);
          return `<p><a href="${back.href.replace(/&/g, "&amp;")}">${email}</a></p>`;
        };
        res.writeHead(200, { "content-type": "text/html" });
        return res.end("<!doctype html><link rel='icon' href='data:,'><title>Accounts</title><h1>Choose an account</h1>" + accounts.map(link).join(""));
      }
      case "/token": {
        const f = Object.fromEntries(new URLSearchParams(body)), q = codes.get(f.code), now = Math.floor(Date.now() / 1000);
        codes.delete(f.code);
        if (!q || createHash("sha256").update(f.code_verifier || "").digest("base64url") !== q.code_challenge) return json(400, { error: "invalid_grant" });
        const text = encode({ alg: "RS256", kid: "key-1" }) + "." + encode({ iss: here, aud: q.client_id, sub: q.email + (provider.renewed.has(q.email) ? " again" : ""), iat: now, exp: now + 300, nonce: q.nonce, email: q.email, email_verified: true, ...(provider.names[q.email] && { name: provider.names[q.email] }) });
        return json(200, { access_token: "not-for-the-board", token_type: "Bearer", id_token: text + "." + createSign("RSA-SHA256").update(text).sign(privateKey, "base64url") });
      }
      default: return json(404, {});
    }
  });
  provider.issuer = "http://127.0.0.1:" + (await listen(server));
  provider.close = () => shut(server);
  return provider;
}

/** Adds https in front of a board, and passes on the Host it received, as docs/server.md asks. */
async function proxy(to) {
  const folder = mkdtempSync(join(tmpdir(), "boardlings-https-")), key = join(folder, "key.pem"), cert = join(folder, "cert.pem");
  const made = spawnSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert, "-days", "2", "-subj", "/CN=board.localhost"], { encoding: "utf8" });
  if (made.status !== 0) throw new Error("openssl did not make a certificate: " + made.stderr);
  const front = {}, server = createSecure({ key: readFileSync(key), cert: readFileSync(cert) }, (req, res) => {
    if (front.full && req.url === "/signin") { res.writeHead(429, { "content-type": "text/html" }); return res.end("<h1>429</h1>"); }
    const on = request({ agent: false, host: "127.0.0.1", port: to, method: req.method, path: req.url, headers: req.headers }, (answer) => { res.writeHead(answer.statusCode, answer.rawHeaders); answer.pipe(res); });
    on.on("error", () => { if (!res.headersSent) res.writeHead(502); res.end(); });
    res.on("close", () => on.destroy());
    req.pipe(on);
  });
  rmSync(folder, { recursive: true, force: true });
  return Object.assign(front, { url: "https://board.localhost:" + (await listen(server)), close: () => shut(server) });
}

/** A board that people enter with an account. `fill` runs before that, while it is still open. */
export async function signedBoard(provider, { fill = async () => {}, spareKey = false, t3 = null } = {}) {
  const it = await board({ demo: false, t3 }), front = await proxy(it.port), close = it.close;
  await fill(it);
  await it.stop();
  it.more = ["--public-url", front.url, "--sign-in", provider.issuer, "--client-id", "board", ...(spareKey ? ["--spare-key"] : [])];
  it.env = { BOARDLINGS_CLIENT_SECRET: "made-up-for-tests" };
  it.output = "";
  await it.start();
  it.url = front.url;
  it.front = front; // `full`: the proxy holds back whoever wants to sign in
  it.close = async () => { await front.close(); await close(); };
  return it;
}
/** From the entry to the board, with the account `email`. */
export async function enterAs(page, email) {
  await page.click("#account-go");
  await page.click("a", email);
  await page.until("the board", () => document.querySelector(".column"));
}
