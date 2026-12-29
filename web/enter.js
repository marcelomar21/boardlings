// The access key page. Shown with --host, --public-url or --require-key.
import { t, translate } from "/strings.js";
const form = document.getElementById("form"), key = document.getElementById("key"), go = document.getElementById("go"), problem = document.getElementById("problem");
translate();
// Only this page's own files open without the key, so the theme script cannot load here: read the saved choice instead.
try { const theme = localStorage.getItem("boardlings-theme"); if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme; } catch { /* storage is off */ }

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
