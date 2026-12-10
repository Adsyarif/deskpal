import { maskFromCanvas } from "./mask";
import type { CharacterRenderer, PackManifest } from "./renderer";
import { clipFor } from "./renderer3d";
import type { CharState } from "./state_machine";

/** Served by the pack protocol from `<data dir>/live2d/`; the user supplies it (proprietary, never bundled). */
// shortcut: Windows URL form only, same as resolvePackBase.
const CORE_URL = "http://pack.localhost/live2dcubismcore.min.js";

let coreLoad: Promise<void> | null = null;

function loadCubismCore(): Promise<void> {
  if ("Live2DCubismCore" in window) return Promise.resolve();
  coreLoad ??= new Promise<void>((resolve, reject) => {
    const s = document.createElement("script");
    s.src = CORE_URL;
    s.onload = () => resolve();
    s.onerror = () => {
      coreLoad = null; // retry once the user installs it
      s.remove();
      reject(new Error("Live2D Cubism Core missing: copy live2dcubismcore.min.js into the app data folder's live2d/ directory"));
    };
    document.head.appendChild(s);
  });
  return coreLoad;
}

export async function createRendererLive2d(manifest: PackManifest, base: string, scale: number): Promise<CharacterRenderer> {
  if (!manifest.model) throw new Error("live2d pack without model");
  await loadCubismCore();
  // cubism4 checks for window.Live2DCubismCore at import time, so it is imported after the core.
  const PIXI = await import("pixi.js");
  await import("@pixi/unsafe-eval"); // shader/uniform paths without new Function (CSP has no 'unsafe-eval')
  const { Live2DModel, MotionPriority } = await import("pixi-live2d-display/cubism4");
  const width = manifest.model.width * scale;
  const height = manifest.model.height * scale;
  const canvas = document.createElement("canvas");
  const app = new PIXI.Application({
    view: canvas,
    width,
    height,
    backgroundAlpha: 0,
    preserveDrawingBuffer: true, // hit mask reads the drawn pixels
    autoStart: false,
    sharedTicker: false,
    resolution: window.devicePixelRatio || 1,
    autoDensity: true,
  });
  try {
    const model = await Live2DModel.from(base + manifest.model.file, { autoUpdate: false, autoHitTest: false, autoFocus: false });
    const fit = Math.min(width / model.width, height / model.height);
    model.scale.set(fit);
    model.anchor.set(0.5, 1);
    model.position.set(width / 2, height);
    app.stage.addChild(model);
    const groups = Object.keys(model.internalModel.motionManager.definitions);
    let state: CharState | null = null;
    let group: string | null = null;
    let last = 0;
    const start = () => {
      if (group) void model.motion(group, undefined, MotionPriority.FORCE);
    };
    return {
      canvas,
      width,
      height,
      play(next) {
        if (next === state) return;
        state = next;
        const g = clipFor(manifest, next, groups);
        if (g === group) return; // same motion group keeps playing, no restart
        group = g;
        start();
      },
      draw(now) {
        const dt = last ? Math.min(now - last, 100) : 0; // ms; clamp after throttled frames
        last = now;
        const spec = state ? (manifest.states[state] ?? manifest.states[manifest.fallback_state]) : undefined;
        if (spec?.loop && !model.internalModel.motionManager.playing) start();
        model.update(dt);
        app.renderer.render(app.stage);
      },
      hitMask: () => maskFromCanvas(canvas),
      dispose() {
        app.destroy(true, { children: true, texture: true, baseTexture: true });
      },
    };
  } catch (err) {
    app.destroy(true, { children: true, texture: true, baseTexture: true });
    throw err;
  }
}
