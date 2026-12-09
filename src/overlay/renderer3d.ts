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

export async function createRenderer3d(manifest: PackManifest, base: string, scale: number): Promise<CharacterRenderer> {
  if (manifest.renderer === "vrm") throw new Error("vrm not supported yet");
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
    const gltf = await new GLTFLoader().loadAsync(base + manifest.model.file);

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
        mixer.update(last ? (now - last) / 1000 : 0);
        last = now;
        renderer.render(scene, cam);
      },
      hitMask: () => maskFromCanvas(renderer.domElement),
      dispose() {
        mixer.stopAllAction();
        mixer.uncacheRoot(gltf.scene);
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
