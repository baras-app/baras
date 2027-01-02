#!/usr/bin/env node
// The receiving end of `just ui-record`: writes the script the dev app injects
// (page list + record.js), then waits for the app to post what it recorded and
// saves it as fixtures/raid.json.
//
// Usage: record-server.mjs INJECT_SCRIPT_PATH
import { createServer } from "node:http";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { PAGES } from "./pages.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const PORT = 14217;
const FIXTURE = join(HERE, "fixtures", "raid.json");
const inject = process.argv[2];
if (!inject) { console.error("usage: record-server.mjs INJECT_SCRIPT_PATH"); process.exit(2); }

mkdirSync(dirname(inject), { recursive: true });
writeFileSync(inject, `window.__uiRecordPages = ${JSON.stringify(PAGES)};\nwindow.__uiRecordTo = "http://127.0.0.1:${PORT}/";\n${readFileSync(join(HERE, "record.js"), "utf8")}`);

const CORS = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Methods": "POST, OPTIONS", "Access-Control-Allow-Headers": "*" };
createServer((req, res) => {
  if (req.method !== "POST") return res.writeHead(204, CORS).end();
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", () => {
    const text = Buffer.concat(chunks).toString("utf8");
    // Kept beside the injected script, for looking into a recording that was rejected
    writeFileSync(join(dirname(inject), "last-recording.json"), text);
    const { missing = [], ...fixture } = JSON.parse(text);
    const encounters = (fixture.invoke?.get_encounter_history ?? []).flatMap((a) => a.value ?? []);
    if (!encounters.length) {
      res.writeHead(422, CORS).end();
      console.error("ui-record: the app recorded no encounters; nothing saved");
      return process.exit(1);
    }
    mkdirSync(dirname(FIXTURE), { recursive: true });
    writeFileSync(FIXTURE, JSON.stringify(fixture));
    res.writeHead(200, CORS).end();
    console.log(`\nui-record: saved ${FIXTURE}`);
    console.log(`  ${(text.length / 1e6).toFixed(1)} MB, ${Object.keys(fixture.invoke).length} backend commands, ${encounters.length} encounters`);
    for (const m of missing) console.log(`  not found while recording: ${m.page}  ${m.selector}`);
    console.log("  Close the app window to finish.");
    process.exit(0);
  });
}).listen(PORT, "127.0.0.1", () => console.log(`ui-record: waiting for the app to record (${PAGES.length} pages)`));
