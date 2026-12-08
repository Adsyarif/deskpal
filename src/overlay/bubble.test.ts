import { describe, expect, it } from "vitest";
import { clampPosition, placeBubble, shouldShow } from "./bubble";

const screen = { w: 1000, h: 800 };

describe("placeBubble", () => {
  it("sits centered above the character", () => {
    expect(placeBubble({ x: 400, y: 500, w: 128, h: 128 }, { w: 200, h: 60 }, screen)).toEqual({ x: 364, y: 432, below: false });
  });
  it("flips below at the top edge and clamps at the sides", () => {
    const p = placeBubble({ x: -20, y: 10, w: 128, h: 128 }, { w: 200, h: 60 }, screen);
    expect(p).toEqual({ x: 0, y: 146, below: true });
    expect(placeBubble({ x: 950, y: 500, w: 128, h: 128 }, { w: 200, h: 60 }, screen).x).toBe(800);
  });
});

describe("clampPosition", () => {
  it("keeps the character fully on screen", () => {
    expect(clampPosition(-5, 9999, { w: 128, h: 128 }, screen)).toEqual({ x: 0, y: 672 });
  });
});

describe("shouldShow", () => {
  it("low_priority_social_does_not_replace_alert", () => {
    expect(shouldShow(2, 5000, 0, 1000)).toBe(false);
    expect(shouldShow(2, 5000, 0, 6000)).toBe(true);
    expect(shouldShow(2, 5000, 3, 1000)).toBe(true);
  });
});
