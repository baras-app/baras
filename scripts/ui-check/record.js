// Paste into the web inspector of the dev app started with `just ui-record`,
// visit every page ui-check visits (scripts/ui-check/pages.mjs), then run
// __uiRecordDump() to download the fixture ui-check replays.
(() => {
  if (window.__uiRecord) return "already recording";
  const record = (window.__uiRecord = { invoke: {}, events: {} });
  const core = window.__TAURI__.core;
  const realInvoke = core.invoke;
  const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

  // The frontend looks invoke up on every call, so replacing it here is enough
  core.invoke = async (cmd, args, options) => {
    const value = await realInvoke(cmd, args, options);
    try {
      const answers = (record.invoke[cmd] ??= []);
      const entry = { args: args ?? null, value: structuredClone(value) };
      const at = answers.findIndex((a) => same(a.args, args));
      if (at >= 0) answers[at] = entry;
      else answers.push(entry);
    } catch {}
    return value;
  };
  // Listeners registered at startup are out of reach: keep the last session update ourselves
  window.__TAURI__.event.listen("session-updated", (e) => (record.events["session-updated"] = e.payload));

  window.__uiRecordDump = () => {
    const encounters = (record.invoke.get_encounter_history ?? []).flatMap((a) => a.value ?? []);
    if (!encounters.length) return alert("ui-check: no encounters recorded. Open a log with data (just ui-record) and select a boss encounter first.");
    const opened = Object.keys(record.invoke).some((cmd) => cmd.startsWith("query_"));
    if (!opened) return alert("ui-check: no encounter was opened. Select a boss encounter and visit the Analysis views first.");
    const blob = new Blob([JSON.stringify({ recorded: new Date().toISOString(), ...record })], { type: "application/json" });
    const link = Object.assign(document.createElement("a"), { href: URL.createObjectURL(blob), download: "raid.json" });
    link.click();
    return `${Object.keys(record.invoke).length} commands, ${encounters.length} encounters`;
  };
  return "recording backend answers; run __uiRecordDump() when every page has been visited";
})();
