import { afterEach, describe, expect, it, vi } from "vitest";
import { computeAlphaMask, maskForPack, masksEqual } from "./mask";
import type { PackManifest } from "./renderer";

/** 4x4 sheet, 2x2 frames; sets alpha at the given sheet pixels. */
function sheet(alphas: Array<[number, number, number]>) {
  const data = new Uint8ClampedArray(4 * 4 * 4);
  for (const [x, y, a] of alphas) data[(y * 4 + x) * 4 + 3] = a;
  return data;
}
const frames = [
  { col: 0, row: 0 },
  { col: 1, row: 0 },
];

describe("computeAlphaMask", () => {
  it("unions frames into the grid", () => {
    // frame 0 opaque at (0,0); frame 1 (sheet x 2..3) opaque at frame-local (1,1) = sheet (3,1)
    const m = computeAlphaMask(sheet([[0, 0, 255], [3, 1, 255]]), 4, 2, 2, frames, 2);
    expect(Array.from(m)).toEqual([1, 0, 0, 1]);
  });

  it("treats alpha 15 as transparent and 16 as opaque", () => {
    expect(Array.from(computeAlphaMask(sheet([[0, 0, 15]]), 4, 2, 2, frames, 2))).toEqual([0, 0, 0, 0]);
    expect(Array.from(computeAlphaMask(sheet([[0, 0, 16]]), 4, 2, 2, frames, 2))).toEqual([1, 0, 0, 0]);
  });
});

describe("maskForPack", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("returns null when the canvas throws", () => {
    class Boom {
      getContext() {
        throw new Error("tainted");
      }
    }
    vi.stubGlobal("OffscreenCanvas", Boom);
    const manifest = {
      sprite: { image: "s.png", frame_width: 2, frame_height: 2, columns: 2 },
      states: { idle: { row: 0, frames: 2, fps: 1, loop: true } },
    } as unknown as PackManifest;
    expect(maskForPack({ naturalWidth: 4, naturalHeight: 4 } as HTMLImageElement, manifest)).toBeNull();
  });
});

describe("masksEqual", () => {
  const m = (cells: number[]) => ({ cols: 2, rows: 2, cells });
  it("compares null, cells and size", () => {
    expect(masksEqual(null, null)).toBe(true);
    expect(masksEqual(m([1, 0, 0, 1]), m([1, 0, 0, 1]))).toBe(true);
    expect(masksEqual(m([1, 0, 0, 1]), m([1, 1, 0, 1]))).toBe(false);
    expect(masksEqual(m([1, 0, 0, 1]), null)).toBe(false);
    expect(masksEqual(null, m([1, 0, 0, 1]))).toBe(false);
  });
});
