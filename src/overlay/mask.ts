import type { HitMask } from "../shared/bindings";
import type { PackManifest } from "./renderer";

/**
 * Coarse opacity grid (grid x grid, row-major, 1 = opaque) over one frame box:
 * the union of the given frames of the sheet. A cell is opaque if any pixel has alpha >= threshold.
 */
export function computeAlphaMask(
  data: Uint8ClampedArray,
  sheetW: number,
  frameW: number,
  frameH: number,
  frames: Array<{ col: number; row: number }>,
  grid = 32,
  threshold = 16,
): Uint8Array {
  const out = new Uint8Array(grid * grid);
  for (const { col, row } of frames) {
    for (let py = 0; py < frameH; py++) {
      const cy = Math.floor((py * grid) / frameH);
      const base = ((row * frameH + py) * sheetW + col * frameW) * 4 + 3;
      for (let px = 0; px < frameW; px++) {
        if (data[base + px * 4] >= threshold) out[cy * grid + Math.floor((px * grid) / frameW)] = 1;
      }
    }
  }
  return out;
}

/** Mask for every frame of every state in the pack; null on any failure (full-rect hit area). */
export function maskForPack(img: HTMLImageElement, manifest: PackManifest, grid = 32): HitMask | null {
  try {
    const s = manifest.sprite;
    if (!s) return null;
    const w = img.naturalWidth, h = img.naturalHeight;
    const canvas = typeof OffscreenCanvas !== "undefined" ? new OffscreenCanvas(w, h) : Object.assign(document.createElement("canvas"), { width: w, height: h });
    const ctx = canvas.getContext("2d") as CanvasRenderingContext2D | null;
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0);
    const { data } = ctx.getImageData(0, 0, w, h);
    const frames: Array<{ col: number; row: number }> = [];
    for (const st of Object.values(manifest.states)) {
      if (!st) continue;
      for (let col = 0; col < (st.frames ?? 0); col++) frames.push({ col, row: st.row ?? 0 });
    }
    const cells = computeAlphaMask(data, w, s.frame_width, s.frame_height, frames, grid);
    return { cols: grid, rows: grid, cells: Array.from(cells) };
  } catch {
    return null;
  }
}

export function masksEqual(a: HitMask | null, b: HitMask | null): boolean {
  if (!a || !b) return a === b;
  return a.cols === b.cols && a.rows === b.rows && a.cells.length === b.cells.length && a.cells.every((c, i) => c === b.cells[i]);
}

let scratch: HTMLCanvasElement | null = null;

/** Mask of what is currently drawn on a (WebGL or 2D) canvas; null on any failure. */
export function maskFromCanvas(canvas: HTMLCanvasElement, grid = 32): HitMask | null {
  try {
    const { width: w, height: h } = canvas;
    scratch ??= document.createElement("canvas");
    if (scratch.width !== w || scratch.height !== h) Object.assign(scratch, { width: w, height: h });
    const ctx = scratch.getContext("2d", { willReadFrequently: true });
    if (!ctx || !w || !h) return null;
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(canvas, 0, 0);
    const cells = computeAlphaMask(ctx.getImageData(0, 0, w, h).data, w, w, h, [{ col: 0, row: 0 }], grid);
    return { cols: grid, rows: grid, cells: Array.from(cells) };
  } catch {
    return null;
  }
}
