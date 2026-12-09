import { describe, expect, it } from "vitest";
import type { PackManifest } from "./renderer";
import { clipFor, expressionFor, frameCamera, vrmOrThrow } from "./renderer3d";

const manifest = {
  renderer: "gltf",
  fallback_state: "idle",
  states: {
    idle: { loop: true, clip: "Idle" },
    happy: { loop: false, clip: "Happy" },
    alert: { loop: false, clip: "Alert" },
  },
} as unknown as PackManifest;

describe("clipFor", () => {
  it("returns the state clip when present", () => {
    expect(clipFor(manifest, "happy", ["Idle", "Happy"])).toBe("Happy");
  });
  it("falls back when the state clip is missing", () => {
    expect(clipFor(manifest, "alert", ["Idle", "Happy"])).toBe("Idle");
    expect(clipFor(manifest, "sleep", ["Idle"])).toBe("Idle");
  });
  it("returns null when nothing matches", () => {
    expect(clipFor(manifest, "happy", [])).toBeNull();
  });
});

describe("frameCamera", () => {
  it("targets the box center and scales with height", () => {
    const a = frameCamera({ min: [-0.5, 0, -0.5], max: [0.5, 1, 0.5] }, 1, 30);
    expect(a.target).toEqual([0, 0.5, 0]);
    expect(a.distance).toBeGreaterThan(0);
    const b = frameCamera({ min: [-0.5, 0, -0.5], max: [0.5, 2, 0.5] }, 1, 30);
    expect(b.distance / a.distance).toBeCloseTo(2, 1);
    expect(Math.abs(b.distance / a.distance - 2)).toBeLessThan(0.02);
  });
});

describe("expressionFor", () => {
  it("maps states to expression weights", () => {
    expect(expressionFor("happy")).toEqual({ happy: 1 });
    expect(expressionFor("alert")).toEqual({ surprised: 1 });
    expect(expressionFor("sleep")).toEqual({ relaxed: 1 });
    expect(expressionFor("talk")).toEqual({ aa: 0.5 });
    expect(expressionFor("idle")).toEqual({});
  });
});

describe("vrmOrThrow", () => {
  it("throws when the model has no VRM", () => {
    expect(() => vrmOrThrow({})).toThrow("not a VRM model");
  });
  it("returns the VRM", () => {
    expect(vrmOrThrow({ vrm: 1 })).toBe(1);
  });
});
