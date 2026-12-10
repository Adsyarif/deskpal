import type { HitMask } from "../shared/bindings";
import type { CharState, StateSpec } from "./state_machine";

/** Character pack manifest v2 (sprite, gltf, vrm or live2d renderer). */
export interface PackManifest {
  manifest_version: 2;
  id: string;
  name: string;
  renderer: "sprite" | "gltf" | "vrm" | "live2d";
  sprite?: { image: string; frame_width: number; frame_height: number; columns: number };
  model?: { file: string; width: number; height: number };
  states: Partial<Record<CharState, StateSpec & { row?: number; frames?: number; fps?: number; clip?: string }>>;
  fallback_state: CharState;
  /** Point inside a frame that sits on the floor / position. */
  anchor: { x: number; y: number };
  bubble_offset: { x: number; y: number };
  floor_mode: "ground" | "float";
}

/** Backend-neutral renderer: overlay logic never knows sprite vs 3D. */
export interface CharacterRenderer {
  readonly canvas: HTMLCanvasElement;
  /** Size in CSS px at scale 1. */
  readonly width: number;
  readonly height: number;
  /** Source sheet, when the backend has one (used for hit masks). */
  readonly image?: HTMLImageElement;
  /** Live hit mask for backends without a sheet (3D); recomputed periodically. */
  hitMask?(): HitMask | null;
  play(state: CharState, now: number): void;
  draw(now: number): void;
  dispose(): void;
}

export const BUILTIN_PACK = "pal_classic";

/** URL base for a pack: installed packs come from the `pack` scheme, anything else falls back to the built-in. */
export function resolvePackBase(packId: string, installed: string[]): string {
  if (packId !== BUILTIN_PACK && installed.includes(packId)) {
    // shortcut: Windows URL form only (pack://localhost/ elsewhere), add a platform check if we ship macOS/Linux.
    return `http://pack.localhost/${encodeURIComponent(packId)}/`;
  }
  return `/packs/${BUILTIN_PACK}/`;
}

export async function loadPack(packId: string, installed: string[]): Promise<{ manifest: PackManifest; base: string }> {
  const base = resolvePackBase(packId, installed);
  const res = await fetch(base + "manifest.json");
  if (!res.ok) throw new Error(`pack ${packId}: manifest ${res.status}`);
  return { manifest: (await res.json()) as PackManifest, base };
}

export async function createRenderer(manifest: PackManifest, base: string, scale: number): Promise<CharacterRenderer> {
  // Model backends load their engines lazily so sprite-only users never download them.
  if (manifest.renderer === "live2d") return (await import("./renderer_live2d")).createRendererLive2d(manifest, base, scale);
  if (manifest.renderer !== "sprite") return (await import("./renderer3d")).createRenderer3d(manifest, base, scale);
  if (!manifest.sprite) throw new Error("sprite pack without sprite");
  const img = new Image();
  img.crossOrigin = "anonymous"; // installed packs are cross-origin; needs ACAO on the pack protocol or the canvas taints
  img.src = base + manifest.sprite.image;
  await img.decode();
  return new SpriteRenderer(manifest, img, scale);
}

export class SpriteRenderer implements CharacterRenderer {
  readonly canvas = document.createElement("canvas");
  readonly width: number;
  readonly height: number;
  private state: CharState = "idle";
  private since = 0;
  private ctx: CanvasRenderingContext2D;

  constructor(
    private m: PackManifest,
    readonly image: HTMLImageElement,
    scale: number,
  ) {
    const s = m.sprite!;
    this.width = s.frame_width * scale;
    this.height = s.frame_height * scale;
    const dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(this.width * dpr);
    this.canvas.height = Math.round(this.height * dpr);
    this.canvas.style.width = `${this.width}px`;
    this.canvas.style.height = `${this.height}px`;
    this.ctx = this.canvas.getContext("2d")!;
  }

  play(state: CharState, now: number) {
    if (state !== this.state) {
      this.state = state;
      this.since = now;
    }
  }

  draw(now: number) {
    const s = this.m.sprite!;
    const spec = this.m.states[this.state] ?? this.m.states[this.m.fallback_state] ?? this.m.states.idle;
    if (!spec?.frames) return;
    const n = Math.floor(((now - this.since) / 1000) * (spec.fps ?? 0));
    const frame = spec.loop ? n % spec.frames : Math.min(n % spec.frames, spec.frames - 1);
    const sx = (frame % s.columns) * s.frame_width;
    const sy = (spec.row ?? 0) * s.frame_height;
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.ctx.drawImage(this.image, sx, sy, s.frame_width, s.frame_height, 0, 0, this.canvas.width, this.canvas.height);
  }

  dispose() {
    this.canvas.remove();
  }
}
