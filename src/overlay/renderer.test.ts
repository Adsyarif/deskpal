import { describe, expect, it } from "vitest";
import { resolvePackBase } from "./renderer";

describe("resolvePackBase", () => {
  it("serves the built-in pack from public/", () => {
    expect(resolvePackBase("pal_classic", [])).toBe("/packs/pal_classic/");
  });
  it("serves installed packs from the pack scheme", () => {
    expect(resolvePackBase("cat", ["cat"])).toBe("http://pack.localhost/cat/");
  });
  it("falls back to pal_classic for a missing pack", () => {
    expect(resolvePackBase("gone", [])).toBe("/packs/pal_classic/");
  });
});
