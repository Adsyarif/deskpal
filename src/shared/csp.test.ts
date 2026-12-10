import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const csp: string = conf.app.security.csp;
const directive = (name: string) => csp.split(";").map((d) => d.trim()).find((d) => d.startsWith(name + " ")) ?? "";

describe("production CSP", () => {
  // The built-in pack is fetched from the app origin (tauri.localhost); dev serves it from Vite, which hides a missing 'self'.
  it("lets the overlay fetch bundled pack files", () => {
    expect(directive("connect-src").split(/\s+/)).toContain("'self'");
  });

  it("lets the overlay fetch imported packs", () => {
    expect(directive("connect-src")).toContain("http://pack.localhost");
  });
});
