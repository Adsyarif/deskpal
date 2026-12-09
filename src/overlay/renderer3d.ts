import { maskFromCanvas } from "./mask";
import type { CharacterRenderer, PackManifest } from "./renderer";
import type { CharState } from "./state_machine";

/** Clip for a state: its own, then the fallback state's, then idle's; null = static pose. */
export function clipFor(manifest: PackManifest, state: CharState, available: string[]): string | null {
  for (const s of [state, manifest.fallback_state, "idle" as const]) {
    const clip = manifest.states[s]?.clip;
    if (clip && available.includes(clip)) return clip;
  }
  return null;
}

/** Camera distance that fits the box (10% margin) for a vertical fov, looking at its center. */
export function frameCamera(
  box: { min: [number, number, number]; max: [number, number, number] },
  aspect: number,
  fovDeg: number,
): { distance: number; target: [number, number, number] } {
  const tan = Math.tan((fovDeg * Math.PI) / 360);
  const h = box.max[1] - box.min[1];
  const w = box.max[0] - box.min[0];
  const distance = Math.max(h / 2 / tan, w / 2 / (tan * aspect)) * 1.1;
  const target = [0, 1, 2].map((i) => (box.min[i] + box.max[i]) / 2) as [number, number, number];
  return { distance, target };
}

type Expr = "happy" | "surprised" | "relaxed" | "aa";
const EXPR: Partial<Record<CharState, Partial<Record<Expr, number>>>> = {
  happy: { happy: 1 },
  alert: { surprised: 1 },
  sleep: { relaxed: 1 },
  talk: { aa: 0.5 },
};

/** Target VRM expression weights for a state; talk's mouth flap is modulated in draw. */
export function expressionFor(state: CharState): Partial<Record<Expr, number>> {
  return { ...EXPR[state] };
}

export function vrmOrThrow<T>(userData: { vrm?: T }): T {
  if (userData.vrm === undefined) throw new Error("not a VRM model");
  return userData.vrm;
}

export async function createRenderer3d(manifest: PackManifest, base: string, scale: number): Promise<CharacterRenderer> {
  if (!manifest.model) throw new Error("3D pack without model");
  const THREE = await import("three");
  const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
  const width = manifest.model.width * scale;
  const height = manifest.model.height * scale;

  const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, preserveDrawingBuffer: true });
  try {
    renderer.setClearColor(0, 0);
    renderer.setPixelRatio(window.devicePixelRatio || 1);
    renderer.setSize(width, height);
    const loader = new GLTFLoader();
    // three-vrm is imported only here, so gltf-only packs never load its chunk
    const VRM = manifest.renderer === "vrm" ? await import("@pixiv/three-vrm") : null;
    if (VRM) loader.register((p) => new VRM.VRMLoaderPlugin(p));
    const gltf = await loader.loadAsync(base + manifest.model.file);
    const vrm = VRM ? vrmOrThrow<import("@pixiv/three-vrm").VRM>(gltf.userData) : null;
    if (VRM && vrm) {
      VRM.VRMUtils.removeUnnecessaryVertices(gltf.scene);
      VRM.VRMUtils.combineSkeletons(gltf.scene);
      VRM.VRMUtils.rotateVRM0(vrm);
    }

    const scene = new THREE.Scene();
    scene.add(gltf.scene, new THREE.AmbientLight(0xffffff, 0.8));
    const sun = new THREE.DirectionalLight(0xffffff, 1.2);
    sun.position.set(1, 2, 3);
    scene.add(sun);

    const bounds = new THREE.Box3().setFromObject(gltf.scene);
    const cam = new THREE.PerspectiveCamera(30, width / height, 0.01, 1000);
    const { distance, target } = frameCamera({ min: bounds.min.toArray(), max: bounds.max.toArray() }, width / height, 30);
    cam.position.set(target[0], target[1], target[2] + distance);
    cam.lookAt(...target);

    const mixer = new THREE.AnimationMixer(gltf.scene);
    const names = gltf.animations.map((a) => a.name);
    let state: CharState | null = null;
    let action: import("three").AnimationAction | null = null;
    let last = 0;
    const weights: Record<Expr, number> = {
      happy: 0,
      surprised: 0,
      relaxed: 0,
      aa: 0,
    };
    let breath = 0;
    let blinkIn = 3 + Math.random() * 3; // seconds to next blink (legacy Blinker, simplified)
    let blinkT = -1; // time into the current blink, -1 = eyes open

    renderer.render(scene, cam); // first frame now, so hitMask() is valid before the loop draws

    return {
      canvas: renderer.domElement,
      width,
      height,
      play(next, _now) {
        if (next === state) return;
        state = next;
        const name = clipFor(manifest, next, names);
        const clip = name ? THREE.AnimationClip.findByName(gltf.animations, name) : null;
        const prev = action;
        action = clip ? mixer.clipAction(clip) : null;
        if (action && action === prev) return; // same clip: keep playing, no pop
        if (action) {
          // loop comes from the state that owns the resolved clip (fallback/idle may differ from the requested one)
          const owner = [next, manifest.fallback_state, "idle" as const].find((st) => manifest.states[st]?.clip === name);
          const loop = (owner && manifest.states[owner]?.loop) ?? true;
          action.reset().setLoop(loop ? THREE.LoopRepeat : THREE.LoopOnce, Infinity);
          action.clampWhenFinished = !loop;
          action.play();
          if (prev && prev !== action) action.crossFadeFrom(prev, 0.2, false);
        } else prev?.fadeOut(0.2);
      },
      draw(now) {
        const dt = last ? Math.min((now - last) / 1000, 0.1) : 0; // clamp: spring bones explode after throttling
        last = now;
        mixer.update(dt);
        if (vrm) {
          const em = vrm.expressionManager;
          const goal = state ? expressionFor(state) : {};
          if (state === "talk") goal.aa = 0.5 + 0.5 * Math.sin(now / 90);
          const k = 1 - Math.exp(-10 * dt);
          for (const e of Object.keys(weights) as Expr[]) {
            weights[e] += ((goal[e] ?? 0) - weights[e]) * k;
            em?.setValue(e, weights[e]);
          }
          let blink = 0;
          if (weights.happy <= 0.5) {
            blinkIn -= dt;
            if (blinkIn <= 0 && blinkT < 0) blinkT = 0;
            if (blinkT >= 0) {
              blinkT += dt;
              const d = 0.16;
              blink = blinkT < d / 2 ? blinkT / (d / 2) : Math.max(0, 1 - (blinkT - d / 2) / (d / 2));
              if (blinkT >= d) {
                blinkT = -1;
                blinkIn = 3 + Math.random() * 3;
              }
            }
          }
          em?.setValue("blink", blink);
          const chest = vrm.humanoid?.getNormalizedBoneNode("chest");
          if (chest) {
            // additive: keep whatever the clip posed, only apply this frame's breath delta
            const b = 0.02 * Math.sin((now / 1000) * 1.6);
            chest.rotation.x += b - breath;
            breath = b;
          }
          vrm.update(dt);
        }
        renderer.render(scene, cam);
      },
      hitMask: () => maskFromCanvas(renderer.domElement),
      dispose() {
        mixer.stopAllAction();
        mixer.uncacheRoot(gltf.scene);
        if (VRM && vrm) VRM.VRMUtils.deepDispose(vrm.scene);
        gltf.scene.traverse((o) => {
          const mesh = o as import("three").Mesh;
          mesh.geometry?.dispose();
          for (const m of [mesh.material ?? []].flat()) {
            for (const v of Object.values(m)) if (v instanceof THREE.Texture) v.dispose();
            m.dispose();
          }
        });
        renderer.dispose();
        renderer.forceContextLoss();
        renderer.domElement.remove();
      },
    };
  } catch (err) {
    renderer.dispose();
    renderer.forceContextLoss();
    throw err;
  }
}
