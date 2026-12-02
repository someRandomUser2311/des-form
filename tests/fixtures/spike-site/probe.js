// Spike probes for the preview protocol. Results go into #probe-results and are
// posted to the parent window as { kilnProbe } so the debug page can log them.
import { moduleOk, describe } from "./lib/util.js";

const results = {};
const record = (name, pass, detail) => (results[name] = { pass: Boolean(pass), detail: String(detail) });
const violations = [];
document.addEventListener("securitypolicyviolation", (e) => violations.push(`${e.effectiveDirective} ${e.blockedURI}`));

async function run() {
  record("es-module-import", moduleOk, "imported ./lib/util.js");

  try {
    const data = await (await fetch("data.json")).json();
    record("fetch-local-json", data.ok === true, JSON.stringify(data));
  } catch (e) {
    record("fetch-local-json", false, e);
  }

  try {
    const faces = await document.fonts.load('16px "Spike Serif"');
    record("local-font", faces.length > 0 && document.fonts.check('16px "Spike Serif"'), `${faces.length} face(s) loaded`);
  } catch (e) {
    record("local-font", false, e);
  }

  // The preview must never reach the app's IPC or the parent document.
  record("no-tauri-globals", !("__TAURI_INTERNALS__" in window) && !("__TAURI__" in window),
    `__TAURI_INTERNALS__ ${"__TAURI_INTERNALS__" in window ? "present" : "absent"}`);
  let parentDoc;
  try { parentDoc = window.parent.document ? "READABLE" : "blocked"; } catch { parentDoc = "blocked"; }
  record("parent-document-blocked", parentDoc === "blocked", parentDoc);
  for (const url of ["ipc://localhost/app_info", "http://ipc.localhost/app_info"]) {
    try {
      const r = await fetch(url, { method: "POST", body: "{}", headers: { "Content-Type": "application/json" } });
      record(`ipc-blocked ${url}`, false, `got HTTP ${r.status}`);
    } catch (e) {
      record(`ipc-blocked ${url}`, true, `refused (${e.name})`);
    }
  }

  // Remote scripts are blocked in both asset modes.
  await new Promise((resolve) => {
    const s = document.createElement("script");
    s.src = "https://example.com/kiln-csp-probe.js";
    s.onload = () => { record("remote-script-blocked", false, "loaded"); s.remove(); resolve(); };
    s.onerror = () => { record("remote-script-blocked", true, "blocked"); s.remove(); resolve(); };
    document.head.append(s);
  });
  record("csp-violations-seen", violations.length > 0, violations.join(" | ") || "none");

  document.getElementById("probe-results").textContent = describe(results);
  window.parent.postMessage({ kilnProbe: results, page: location.pathname }, "*");
}

run();
