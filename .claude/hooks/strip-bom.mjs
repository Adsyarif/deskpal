// PostToolUse hook (Edit|Write): removes a UTF-8 BOM from the edited file.
// A BOM breaks tauri-build's JSON config parsing and adds noise to diffs.
import { readFileSync, writeFileSync } from "node:fs";

let input = "";
process.stdin.on("data", (c) => (input += c));
process.stdin.on("end", () => {
  try {
    const path = JSON.parse(input.replace(/^﻿/, ""))?.tool_input?.file_path;
    if (!path) return;
    const buf = readFileSync(path);
    if (buf.length >= 3 && buf[0] === 0xef && buf[1] === 0xbb && buf[2] === 0xbf) {
      writeFileSync(path, buf.subarray(3));
      console.log(`strip-bom: removed BOM from ${path}`);
    }
  } catch {
    // Never block the tool call over a missing/binary file.
  }
});
