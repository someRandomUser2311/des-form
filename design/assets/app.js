/* Shared behaviour for the Kiln HTML design previews.
   - renders the sidebar into <aside class="sidebar" data-sidebar="<key>">
   - injects the review pill (screen switcher + theme toggle) — preview-only chrome
   - wires tabs, segmented controls, modals/drawers, toasts
   Page scripts can call Kiln.toast("…"). */
(function () {
  const SCREENS = [
    ["index.html", "Overview & flows"],
    ["onboarding.html", "First run · connect a model"],
    ["home.html", "Home · new design"],
    ["projects.html", "Projects"],
    ["studio.html", "Studio · chat, inspect, edit, comment"],
    ["animate.html", "Studio · animate (UI motion)"],
    ["history.html", "Studio · history & compare"],
    ["design-systems.html", "Design systems"],
    ["library.html", "Skills & templates"],
    ["usage.html", "Usage · tokens & cost"],
    ["settings.html", "Settings · providers & models"],
  ];
  const here = location.pathname.split("/").pop() || "index.html";

  /* ---------- theme ---------- */
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch (e) {} },
  };
  const savedTheme = store.get("kiln-theme");
  if (savedTheme) document.documentElement.dataset.theme = savedTheme;
  function toggleTheme() {
    const cur = document.documentElement.dataset.theme ||
      (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    const next = cur === "dark" ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    store.set("kiln-theme", next);
  }

  /* ---------- sidebar ---------- */
  function renderSidebar(el) {
    const key = el.dataset.sidebar;
    const item = (k, href, icon, label, extra = "") =>
      `<a href="${href}" class="${k === key ? "active" : ""}"><i data-lucide="${icon}"></i>${label}${extra}</a>`;
    el.innerHTML = `
      <div class="titlebar"><div class="traffic"><span></span><span></span><span></span></div></div>
      <div class="brand"><div class="brand-mark">K</div>Kiln<span class="spacer"></span>
        <button class="btn ghost icon sm" data-tip="Search  ⌘K"><i data-lucide="search"></i></button></div>
      <div style="padding:0 12px 10px"><a class="btn dark" style="width:100%" href="home.html"><i data-lucide="plus"></i>New design</a></div>
      <nav class="nav">
        ${item("home", "home.html", "house", "Home")}
        ${item("projects", "projects.html", "layout-grid", "Projects", '<span class="count">12</span>')}
        ${item("design-systems", "design-systems.html", "palette", "Design systems")}
        ${item("library", "library.html", "book-open", "Skills & templates")}
        ${item("usage", "usage.html", "activity", "Usage")}
      </nav>
      <div class="nav-label">Recent</div>
      <nav class="nav">
        <a href="studio.html"><span class="swatch" style="background:#d9c7a7"></span><span class="truncate">Fieldnote landing page</span></a>
        <a href="studio.html"><span class="swatch" style="background:#1f2937"></span><span class="truncate">Ops metrics dashboard</span></a>
        <a href="studio.html"><span class="swatch" style="background:#c7d2fe"></span><span class="truncate">Q4 board update deck</span></a>
        <a href="studio.html"><span class="swatch" style="background:#bbf7d0"></span><span class="truncate">Onboarding flow v2</span></a>
      </nav>
      <div class="sidebar-foot">
        <nav class="nav" style="padding:0">
          ${item("settings", "settings.html", "settings", "Settings")}
        </nav>
        <a href="settings.html#roles" class="row" style="margin-top:8px;padding:8px;border-radius:8px;background:var(--surface);border:1px solid var(--border);color:var(--text)">
          <span class="dot success"></span>
          <span class="grow" style="min-width:0"><span class="small" style="display:block;font-weight:560">Model roles · Auto</span>
          <span class="xs subtle truncate" style="display:block">claude-sonnet · gpt-4.1-mini · +2</span></span>
          <i data-lucide="chevrons-up-down" class="icon-sm subtle"></i>
        </a>
      </div>`;
  }

  /* ---------- review pill (preview chrome only) ---------- */
  function renderPill() {
    const pill = document.createElement("div");
    pill.className = "review-pill";
    const idx = SCREENS.findIndex(s => s[0] === here);
    const prev = SCREENS[(idx - 1 + SCREENS.length) % SCREENS.length];
    const next = SCREENS[(idx + 1) % SCREENS.length];
    pill.innerHTML = `
      <a href="${prev[0]}" title="Previous screen"><i data-lucide="chevron-left"></i></a>
      <button data-pill-menu><i data-lucide="layers"></i>${idx >= 0 ? idx + 1 + " / " + SCREENS.length : "Screens"}</button>
      <a href="${next[0]}" title="Next screen"><i data-lucide="chevron-right"></i></a>
      <button data-pill-theme title="Toggle light/dark"><i data-lucide="sun-moon"></i></button>
      <div class="menu hidden">${SCREENS.map((s, i) =>
        `<a href="${s[0]}" class="${s[0] === here ? "cur" : ""}"><span class="subtle mono" style="width:18px">${i + 1}</span>${s[1]}</a>`).join("")}</div>`;
    document.body.appendChild(pill);
    const menu = pill.querySelector(".menu");
    pill.querySelector("[data-pill-menu]").onclick = e => { e.stopPropagation(); menu.classList.toggle("hidden"); };
    pill.querySelector("[data-pill-theme]").onclick = toggleTheme;
    document.addEventListener("click", () => menu.classList.add("hidden"));
  }

  /* ---------- tabs: <div data-tabs="g"> <button data-tab="a"> … ; <div data-panel="g:a"> ---------- */
  function wireTabs(root = document) {
    root.querySelectorAll("[data-tabs]").forEach(group => {
      const g = group.dataset.tabs;
      group.querySelectorAll("[data-tab]").forEach(btn => {
        btn.addEventListener("click", () => {
          group.querySelectorAll("[data-tab]").forEach(b => b.classList.toggle("on", b === btn));
          document.querySelectorAll(`[data-panel^="${g}:"]`).forEach(p =>
            p.classList.toggle("hidden", p.dataset.panel !== `${g}:${btn.dataset.tab}`));
          group.dispatchEvent(new CustomEvent("tabchange", { detail: btn.dataset.tab }));
        });
      });
    });
  }

  /* ---------- segmented: <div class="seg" data-seg> ---------- */
  function wireSeg(root = document) {
    root.querySelectorAll(".seg[data-seg]").forEach(seg => {
      seg.querySelectorAll("button").forEach(b => b.addEventListener("click", () => {
        seg.querySelectorAll("button").forEach(x => x.classList.toggle("on", x === b));
        seg.dispatchEvent(new CustomEvent("segchange", { detail: b.dataset.value || b.textContent.trim() }));
      }));
    });
  }

  /* ---------- chips toggles: [data-chips="single|multi"] ---------- */
  function wireChips(root = document) {
    root.querySelectorAll("[data-chips]").forEach(group => {
      const single = group.dataset.chips === "single";
      group.querySelectorAll(".chip").forEach(c => c.addEventListener("click", () => {
        if (single) group.querySelectorAll(".chip").forEach(x => x.classList.toggle("on", x === c));
        else c.classList.toggle("on");
      }));
    });
  }

  /* ---------- modals & drawers: [data-open="#id"], [data-close] ---------- */
  function wireOverlays() {
    document.addEventListener("click", e => {
      const opener = e.target.closest("[data-open]");
      if (opener) { e.preventDefault(); const t = document.querySelector(opener.dataset.open); t && t.classList.add("open"); return; }
      const closer = e.target.closest("[data-close]");
      if (closer) { closer.closest(".overlay, .drawer").classList.remove("open"); return; }
      if (e.target.classList.contains("overlay")) e.target.classList.remove("open");
    });
    document.addEventListener("keydown", e => {
      if (e.key === "Escape") document.querySelectorAll(".overlay.open, .drawer.open").forEach(o => o.classList.remove("open"));
    });
  }

  /* ---------- toast ---------- */
  function toast(msg, icon = "check") {
    let wrap = document.querySelector(".toast-wrap");
    if (!wrap) { wrap = document.createElement("div"); wrap.className = "toast-wrap"; document.body.appendChild(wrap); }
    const t = document.createElement("div");
    t.className = "toast";
    t.innerHTML = `<i data-lucide="${icon}"></i>${msg}`;
    wrap.appendChild(t); icons();
    setTimeout(() => t.remove(), 2600);
  }

  function icons() { if (window.lucide) window.lucide.createIcons(); }

  window.Kiln = { toast, icons, wireTabs, wireSeg, wireChips, toggleTheme };

  document.addEventListener("DOMContentLoaded", () => {
    document.querySelectorAll("[data-sidebar]").forEach(renderSidebar);
    renderPill();
    wireTabs(); wireSeg(); wireChips(); wireOverlays();
    document.querySelectorAll("[data-toast]").forEach(b => b.addEventListener("click", () => toast(b.dataset.toast)));
    icons();
  });
})();
