#!/usr/bin/env node
// ui-check: render every page at small window sizes and fail on clipped,
// off-screen, crushed or unreadably small content. See docs/ui-sizing.md.
//
// Usage: run.mjs [--url URL] [--only ID[,ID]] [--sizes WxH[,WxH]] [--fixtures PATH] [--shell] [--selftest]
//   --shell  visit only the pages that need no log data (no fixture required)
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { findChromium, launch } from "./cdp.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = join(HERE, "out");
const KINDS = ["clipped-text", "offscreen-control", "popover-offscreen", "crushed-scroller", "tiny-table-text", "clipped-number"];
const SIZES = ["1536x790", "1400x860", "1280x650", "960x600"];

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const option = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);
const fail = (message) => { console.error(`ui-check: ${message}`); process.exit(2); };

const binary = findChromium();
if (!binary) fail("no Chromium found; set CHROMIUM=/path");
const detect = readFileSync(join(HERE, "detect.js"), "utf8");

const setSize = (browser, size) => {
  const [width, height] = size.split("x").map(Number);
  return browser.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
};

async function selftest() {
  const browser = await launch(binary);
  try {
    await setSize(browser, "1280x650");
    await browser.send("Page.navigate", { url: pathToFileURL(join(HERE, "selftest.html")).href });
    await browser.sleep(500);
    await browser.evaluate(detect);
    const { issues } = await browser.evaluate("__uiDetect()");
    const found = [...new Set(issues.map((i) => i.kind))].sort();
    const stray = issues.filter((i) => i.expect === "none");
    const misplaced = issues.filter((i) => i.expect !== i.kind && !(i.expect === "clipped-number" && i.kind === "clipped-text"));
    const ok = JSON.stringify(found) === JSON.stringify([...KINDS].sort()) && !stray.length && !misplaced.length;
    console.log(ok ? "selftest: all six kinds detected, clean zone untouched" : "selftest FAILED");
    if (!ok) console.log({ found, stray, misplaced });
    return ok ? 0 : 1;
  } finally { await browser.close(); }
}

/** Run a page's steps. A click waits up to 5s for its element; one that never appears comes back as a missing-target issue (not for optional steps) */
async function runSteps(browser, steps, optional = false) {
  const issues = [];
  // Other tabs stay in the page while hidden and reuse class names: only a visible element counts
  // (and, when a step names a text, only an element containing it)
  const click = ({ click: selector, text = "" }) => browser.evaluate(`(() => {
    const e = [...document.querySelectorAll(${JSON.stringify(selector)})].find((e) =>
      e.getClientRects().length && getComputedStyle(e).visibility !== "hidden" && e.textContent.includes(${JSON.stringify(text)}));
    e?.click();
    return !!e;
  })()`);
  for (const step of steps) {
    if (step.click) {
      let hit = await click(step);
      for (let i = 0; i < 20 && !hit && !optional; i++) {
        await browser.sleep(250);
        hit = await click(step);
      }
      if (!hit && !optional) issues.push({ kind: "missing-target", el: step.click, text: step.text ?? "" });
      await browser.sleep(400);
    } else if (step.key) {
      for (const type of ["keyDown", "keyUp"]) await browser.send("Input.dispatchKeyEvent", { type, key: step.key, code: step.key });
    } else if (step.resize) {
      await setSize(browser, step.resize);
      await browser.sleep(400);
    } else if (step.wait) await browser.sleep(step.wait);
  }
  return issues;
}

/** A check that passes because the pages were blank proves nothing: refuse a fixture without encounters */
function loadFixtures(path) {
  let fixtures;
  try { fixtures = JSON.parse(readFileSync(path, "utf8")); }
  catch { fail(`no fixture at ${path}; record one with "just ui-record" (or pass --shell for the pages that need no data)`); }
  const encounters = (fixtures.invoke?.get_encounter_history ?? []).flatMap((a) => a.value ?? []);
  if (!encounters.length) fail('fixture has no encounters; re-record with "just ui-record"');
  return fixtures;
}

async function main() {
  const url = option("--url", "http://127.0.0.1:1420/");
  try { await fetch(url, { signal: AbortSignal.timeout(3000) }); }
  catch { fail(`nothing is serving ${url}; start it with "just dev"`); }

  const { PAGES } = await import("./pages.mjs");
  const fixtures = flag("--shell") ? {} : loadFixtures(option("--fixtures", join(HERE, "fixtures", "raid.json")));
  const visitable = flag("--shell") ? PAGES.filter((p) => !p.data) : PAGES;
  const only = option("--only", "").split(",").filter(Boolean);
  const pages = only.length ? visitable.filter((p) => only.includes(p.id)) : visitable;
  if (only.length && pages.length !== only.length) fail(`unknown page id in --only (known: ${PAGES.map((p) => p.id).join(", ")})`);
  const sizes = option("--sizes", SIZES.join(",")).split(",");
  const allow = JSON.parse(readFileSync(join(HERE, "allow.json"), "utf8"));
  const stub = readFileSync(join(HERE, "stub.js"), "utf8");
  mkdirSync(OUT, { recursive: true });

  const browser = await launch(binary);
  const report = [];
  try {
    await browser.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__uiFixtures = ${JSON.stringify(fixtures)};\n${stub}\n${detect}` });
    for (const size of sizes) {
      await setSize(browser, size);
      await browser.send("Page.navigate", { url });
      for (let i = 0; i < 50 && !(await browser.evaluate("!!document.querySelector('.app-header')")); i++) await browser.sleep(200);
      await browser.sleep(800);
      for (const page of pages) {
        if (process.env.UI_CHECK_TRACE) console.error(size, page.id);
        const issues = [];
        issues.push(...(await runSteps(browser, page.steps)));
        issues.push(...(await browser.evaluate("__uiDetect()")).issues);
        // A screenshot is for the reader; the detector's verdict does not depend on it
        try {
          await browser.send("Page.bringToFront");
          const shot = await browser.send("Page.captureScreenshot", { format: "png" });
          writeFileSync(join(OUT, `${size}-${page.id}.png`), Buffer.from(shot.data, "base64"));
        } catch (e) { console.error(`note: no screenshot for ${page.id} at ${size} (${e.message})`); }
        for (const issue of issues) {
          const allowed = allow.some((a) => a.page === page.id && a.kind === issue.kind && issue.el.includes(a.el) && (!a.size || a.size === size));
          report.push({ page: page.id, size, allowed, ...issue });
        }
        for (const type of ["keyDown", "keyUp"]) await browser.send("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
        // Left open, a drawer or dialog would sit over every page after this one
        await runSteps(browser, page.cleanup ?? [], true);
        if (page.steps.some((s) => s.resize)) await setSize(browser, size);
        await browser.sleep(200);
      }
    }
    const missing = await browser.evaluate("Object.keys(window.__uiMissing ?? {})");
    if (missing.length) console.log(`note: ${missing.length} backend commands had no recorded answer: ${missing.join(", ")}\n`);
  } finally { await browser.close(); }

  writeFileSync(join(OUT, "report.json"), JSON.stringify(report, null, 1));
  // One line per distinct problem, with the sizes it shows at
  const groups = new Map();
  for (const r of report.filter((r) => !r.allowed)) {
    const key = [r.kind, r.page, r.el, r.text].join("|");
    groups.set(key, { ...r, sizes: [...(groups.get(key)?.sizes ?? []), r.size] });
  }
  for (const g of groups.values()) {
    const fit = g.need ? `  (${g.have}px of ${g.need}px)` : "";
    console.log(`${g.kind.padEnd(18)} ${g.page.padEnd(16)} ${g.sizes.join(" ")}\n    ${g.el}${g.text ? `  "${g.text}"` : ""}${fit}`);
  }
  const allowed = report.filter((r) => r.allowed).length;
  console.log(`\n${groups.size} problem(s) across ${pages.length} pages at ${sizes.join(", ")}${allowed ? `; ${allowed} allowlisted` : ""}. Screenshots: ${OUT}`);
  return groups.size ? 1 : 0;
}

process.exit(await (flag("--selftest") ? selftest() : main()));
