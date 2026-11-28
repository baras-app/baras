// Injected into the dev app by `just ui-record` before the frontend starts.
// Records every backend answer, walks the pages of pages.mjs by itself, and
// posts the result to record-server.mjs, which writes fixtures/raid.json.
// window.__uiRecordPages and window.__uiRecordTo are set by the server's preamble.
(() => {
  if (window.__uiRecord || window.top !== window) return;
  const record = (window.__uiRecord = { invoke: {}, events: {}, missing: [] });
  const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  // Other tabs stay in the page while hidden and reuse class names: only a visible element counts
  // (and, when a step names a text, only an element containing it)
  const visible = (selector, text = "") => [...document.querySelectorAll(selector)].find((e) =>
    e.getClientRects().length && getComputedStyle(e).visibility !== "hidden" && e.textContent.includes(text));

  // Tauri locks its page-side invoke, so the frontend reports each answer here
  // itself (debug builds only: report_answer in app/src/api.rs)
  let lastAnswer = performance.now();
  window.__uiRecordAnswer = (cmd, args, value) => {
    lastAnswer = performance.now();
    try {
      const answers = (record.invoke[cmd] ??= []);
      const entry = { args: args ?? null, value: structuredClone(value) };
      const at = answers.findIndex((a) => same(a.args, args));
      if (at >= 0) answers[at] = entry;
      else answers.push(entry);
    } catch {}
  };

  const banner = (text, color = "#2d6cdf") => {
    let el = document.getElementById("ui-record-banner");
    if (!el) {
      el = Object.assign(document.createElement("div"), { id: "ui-record-banner" });
      el.style.cssText = "position:fixed;left:50%;bottom:12px;transform:translateX(-50%);z-index:99999;padding:8px 14px;border-radius:8px;color:#fff;font:600 14px sans-serif;pointer-events:none";
      document.body.append(el);
    }
    el.style.background = color;
    el.textContent = text;
  };
  // No backend answer has arrived for a moment (capped, in case something polls)
  const settle = async () => {
    for (let waited = 0; waited < 150 && performance.now() - lastAnswer < 500; waited++) await sleep(100);
  };
  const closePopups = async () => {
    for (const el of document.querySelectorAll(".nav-menu-backdrop, .modal-overlay, .modal-backdrop, .context-menu-backdrop")) el.click();
    document.querySelector(".modal-content .modal-close, .modal-content button[title='Close']")?.click();
    await sleep(150);
  };

  // A cleanup step is optional: nothing to close is fine
  const runSteps = async (page, steps, optional = false) => {
    for (const step of steps) {
      if (step.click) {
        let el = visible(step.click, step.text);
        for (let i = 0; i < 40 && !el && !optional; i++) {
          await sleep(250);
          el = visible(step.click, step.text);
        }
        if (el) el.click();
        else if (!optional) record.missing.push({ page: page.id, selector: step.text ? `${step.click} "${step.text}"` : step.click });
        await sleep(250);
        await settle();
      } else if (step.wait) await sleep(step.wait);
    }
  };

  const run = async () => {
    for (let i = 0; i < 600 && !document.querySelector(".app-header"); i++) await sleep(100);
    banner("ui-record: waiting for the log to be parsed…");
    // A large log takes a while: up to ten minutes for the first encounter to appear
    for (let i = 0; i < 6000 && !visible(".sidebar-encounter-item"); i++) await sleep(100);
    if (!visible(".sidebar-encounter-item")) return banner("ui-record: no encounters appeared; nothing recorded", "#b3261e");
    await settle();

    const pages = window.__uiRecordPages;
    for (const [n, page] of pages.entries()) {
      banner(`ui-record: ${page.id} (${n + 1} of ${pages.length}) — please don't click`);
      await runSteps(page, page.steps);
      await closePopups();
      await runSteps(page, page.cleanup ?? [], true);
    }

    banner("ui-record: saving…");
    try {
      const { missing, ...fixture } = record;
      const body = JSON.stringify({ recorded: new Date().toISOString(), missing, ...fixture });
      const reply = await fetch(window.__uiRecordTo, { method: "POST", body });
      banner(reply.ok ? "ui-record: saved. You can close the app." : `ui-record: save failed (${reply.status})`, reply.ok ? "#1b7f3b" : "#b3261e");
    } catch (e) {
      banner(`ui-record: could not reach the recorder (${e.message})`, "#b3261e");
    }
  };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", run);
  else run();
})();
