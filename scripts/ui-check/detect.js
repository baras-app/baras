// Runs inside the page: window.__uiDetect() lists content a small window loses.
// Kinds: clipped-text, offscreen-control, popover-offscreen, crushed-scroller,
// tiny-table-text, clipped-number.
window.__uiDetect = () => {
  const W = innerWidth, H = innerHeight;
  const POPOVERS = ".nav-menu-list, .floating-menu, .session-settings-pop, .modal-content, .context-menu";
  const PRIMARY_LISTS = ".sidebar-encounter-list, .log-table-container";
  const CONTROLS = "button, input, select, a, [role=button]";
  const MIN_SCROLLER_PX = 120, MIN_CELL_PX = 12, MIN_HEADER_PX = 11;
  const NUMBER = /^[\d.,%:\s kKmM+-]+$/;

  const describe = (e) => {
    const parts = [];
    for (let n = e; n && n.nodeType === 1 && parts.length < 3; n = n.parentElement) {
      const cls = typeof n.className === "string" && n.className.trim() ? "." + n.className.trim().split(/\s+/).join(".") : "";
      parts.unshift(n.tagName.toLowerCase() + cls);
    }
    return parts.join(" > ");
  };
  const scrolls = (e, axis) => {
    for (let n = e.parentElement; n; n = n.parentElement) {
      const o = getComputedStyle(n)[axis === "x" ? "overflowX" : "overflowY"];
      if (o === "auto" || o === "scroll") return true;
    }
    return false;
  };
  const ownText = (e) => [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join("").trim();

  const issues = [];
  const seen = new Set();
  const add = (kind, e, extra = {}) => {
    const issue = { kind, el: describe(e), text: e.textContent.trim().replace(/\s+/g, " ").slice(0, 40),
      expect: e.closest("[data-expect]")?.dataset.expect, ...extra };
    const key = kind + issue.el + issue.text;
    if (!seen.has(key)) { seen.add(key); issues.push(issue); }
  };

  for (const e of document.querySelectorAll("body *")) {
    const r = e.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    const s = getComputedStyle(e);
    if (s.visibility === "hidden" || s.display === "none") continue;
    const clipsX = s.overflowX === "hidden" || s.overflowX === "clip";
    const cut = e.scrollWidth > e.clientWidth + 1;
    const isCell = e.tagName === "TD" || e.tagName === "TH";
    const text = e.textContent.trim();

    if (isCell && text && cut && NUMBER.test(text)) add("clipped-number", e, { need: e.scrollWidth, have: e.clientWidth });
    else if (cut && clipsX && text) add("clipped-text", e, { need: e.scrollWidth, have: e.clientWidth });

    if (isCell && ownText(e)) {
      const px = parseFloat(s.fontSize);
      if (px < (e.tagName === "TD" ? MIN_CELL_PX : MIN_HEADER_PX) - 0.01) add("tiny-table-text", e, { have: px });
    }

    if (e.matches(POPOVERS)) {
      if (r.left < -1 || r.top < -1 || r.right > W + 1 || r.bottom > H + 1) add("popover-offscreen", e);
    } else if (e.matches(CONTROLS) && !e.closest(POPOVERS)) {
      if ((r.right > W + 1 && !scrolls(e, "x")) || (r.bottom > H + 1 && !scrolls(e, "y"))) add("offscreen-control", e);
    }

    if ((s.overflowY === "auto" || s.overflowY === "scroll") && r.height < MIN_SCROLLER_PX
      && e.scrollHeight > e.clientHeight + 1 && (e.matches(PRIMARY_LISTS) || e.querySelector("table"))) {
      add("crushed-scroller", e, { need: MIN_SCROLLER_PX, have: Math.round(r.height) });
    }
  }
  return { issues };
};
