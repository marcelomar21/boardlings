// The entry page: the access key, or the account when the board has --sign-in. Shown with --host, --public-url or --require-key.
import { t, translate } from "/strings.js";
const form = document.getElementById("form"), key = document.getElementById("key"), go = document.getElementById("go"), problem = document.getElementById("problem");
translate();
// Only this page's own files open without the key, so the theme script cannot load here: read the saved choice instead.
try { const theme = localStorage.getItem("boardlings-theme"); if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme; } catch { /* storage is off */ }

// The server writes here which doors there are. Without it there is only the key.
const doors = (document.body.dataset.doors || "key").split(" "), byKey = document.getElementById("by-key"), account = document.getElementById("account"), useKey = document.getElementById("use-key"), enter = document.getElementById("account-go"), wrong = document.getElementById("account-problem");
if (doors.includes("account")) {
  account.hidden = false; byKey.hidden = true; useKey.hidden = !doors.includes("key");
  useKey.addEventListener("click", () => { account.hidden = true; byKey.hidden = false; key.focus(); });
  enter.addEventListener("click", async () => {
    if (enter.disabled) return;
    enter.disabled = true;
    wrong.textContent = "";
    try {
      const answer = await fetch("/signin", {
        method: "POST", credentials: "same-origin", cache: "no-store", redirect: "error", signal: AbortSignal.timeout(30000),
        headers: { "X-Boardlings": "1", "Content-Type": "application/json" }, body: JSON.stringify({ choose: location.hash === "#other" }),
      }), { url, error } = await answer.json().catch(() => ({})); // a proxy that refuses does not answer in JSON
      if (answer.ok && /^https?:\/\//.test(url)) return location.assign(url);
      wrong.textContent = t(error === "silent" ? "in_silent" : error === "busy" || answer.status === 429 ? "in_crowded" : "errOther");
    } catch { wrong.textContent = t("err0"); }
    enter.disabled = false;
  });
  // Back from the provider with the browser's own button, the page is as it was left.
  addEventListener("pageshow", () => { enter.disabled = false; });
}

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (go.disabled) return;
  const fail = (text) => { problem.textContent = text; key.setAttribute("aria-invalid", "true"); key.focus(); key.select(); };
  problem.textContent = "";
  key.removeAttribute("aria-invalid");
  if (!key.value.trim()) return fail(t("enterEmpty"));
  go.disabled = true;
  try {
    const answer = await fetch("/enter", {
      method: "POST", credentials: "same-origin", cache: "no-store", redirect: "error", signal: AbortSignal.timeout(20000),
      headers: { "X-Boardlings": "1", "Content-Type": "application/json" }, body: JSON.stringify({ key: key.value.trim() }),
    });
    if (answer.ok) return location.replace("/");
    fail(answer.status === 401 ? t("enterWrong") : answer.status === 429 ? t("enterSlow") : t("errOther"));
  } catch { fail(t("err0")); }
  finally { go.disabled = false; }
});
