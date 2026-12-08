// Memuat model VRM milik pengguna dan menggerakkannya dengan animasi prosedural
// (tanpa file animasi): bernapas, berkedip, melirik kursor, melambai, melompat, dll.
import * as THREE from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { VRMLoaderPlugin, VRMUtils } from '@pixiv/three-vrm';
import { Blinker, actionWeight, pick, rand, lerp } from './anim.js';

export async function loadVRM(arrayBuffer) {
  const loader = new GLTFLoader();
  loader.register((parser) => new VRMLoaderPlugin(parser));
  const gltf = await loader.parseAsync(arrayBuffer, '');
  const vrm = gltf.userData.vrm;
  if (!vrm) throw new Error('File ini bukan model VRM yang valid.');
  VRMUtils.removeUnnecessaryVertices(gltf.scene);
  VRMUtils.combineSkeletons(gltf.scene);
  VRMUtils.rotateVRM0(vrm); // model VRM 0.x dihadapkan ke depan
  vrm.scene.traverse((o) => { o.frustumCulled = false; });
  return new VRMAvatar(vrm);
}

const BONES = ['hips', 'spine', 'chest', 'neck', 'head',
  'leftUpperArm', 'rightUpperArm', 'leftLowerArm', 'rightLowerArm', 'leftHand', 'rightHand',
  'leftUpperLeg', 'rightUpperLeg', 'leftLowerLeg', 'rightLowerLeg'];
const EXPRESSIONS = ['happy', 'surprised', 'relaxed', 'aa', 'blink'];

export class VRMAvatar {
  constructor(vrm) {
    this.vrm = vrm;
    this.root = new THREE.Group();
    this.root.add(vrm.scene);
    this.bones = {};
    for (const b of BONES) this.bones[b] = vrm.humanoid.getNormalizedBoneNode(b);

    this.lookTarget = new THREE.Object3D();
    this.root.add(this.lookTarget);
    if (vrm.lookAt) vrm.lookAt.target = this.lookTarget;

    this.blinker = new Blinker();
    this.time = 0;
    this.action = null;
    this.dragging = false;
    this.dragAmount = 0;
    this.idleTimer = rand(6, 10);

    // Ukur tinggi model dari posisi kepala & kaki
    vrm.scene.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(vrm.scene);
    this.height = box.max.y - box.min.y;
    this.minY = box.min.y;
  }

  get object3D() { return this.root; }
  get fit() {
    const h = this.height;
    return { height: h, width: h * 0.42, centerY: this.minY + h / 2 };
  }
  get headWorld() {
    const head = this.vrm.humanoid.getRawBoneNode('head') || this.bones.head;
    return head.getWorldPosition(new THREE.Vector3());
  }

  react() {
    this.action = { name: pick(['wave', 'jump', 'tilt']), t: 0, duration: 0 };
    this.action.duration = { wave: 2.2, jump: 0.9, tilt: 1.6 }[this.action.name];
  }

  setDragging(v) { this.dragging = v; }

  update(dt, look) {
    this.time += dt;
    const t = this.time;
    const B = this.bones;

    this.idleTimer -= dt;
    if (!this.action && this.idleTimer <= 0) {
      this.action = pick([
        { name: 'lookaround', duration: 3.5 },
        { name: 'stretch', duration: 3 },
        { name: 'sway', duration: 4 },
      ]);
      this.action.t = 0;
      this.idleTimer = rand(9, 18);
    }
    this.dragAmount = lerp(this.dragAmount, this.dragging ? 1 : 0, 1 - Math.pow(0.001, dt));
    const d = this.dragAmount;

    // ---- Pose dasar: berdiri santai sambil bernapas ----
    const breathe = Math.sin(t * 1.8);
    const pose = {
      hips: [0, Math.sin(t * 0.5) * 0.04, 0],
      spine: [breathe * 0.015, 0, Math.sin(t * 0.7) * 0.015],
      chest: [breathe * 0.02, 0, 0],
      neck: [0, look.x * 0.15, 0],
      head: [look.y * 0.2, look.x * 0.3, Math.sin(t * 0.6) * 0.03],
      leftUpperArm: [0, 0, lerp(-1.2, -0.7, d) + breathe * 0.02],
      rightUpperArm: [0, 0, lerp(1.2, 0.7, d) - breathe * 0.02],
      leftLowerArm: [0, -0.15, 0],
      rightLowerArm: [0, 0.15, 0],
      leftHand: [0, 0, 0], rightHand: [0, 0, 0],
      // Kaki menjuntai saat diangkat
      leftUpperLeg: [d * Math.sin(t * 7) * 0.35, 0, 0],
      rightUpperLeg: [-d * Math.sin(t * 7) * 0.35, 0, 0],
      leftLowerLeg: [d * 0.4, 0, 0], rightLowerLeg: [d * 0.4, 0, 0],
    };
    const expr = { happy: 0, surprised: d * 0.7, relaxed: 0, aa: 0, blink: 0 };
    let offsetY = 0;

    // ---- Aksi (reaksi klik atau gerakan santai acak) ----
    if (this.action) {
      const a = this.action;
      a.t += dt;
      const p = a.t / a.duration;
      const w = actionWeight(a.t, a.duration);
      const set = (bone, x, y, z) => {
        const q = pose[bone];
        pose[bone] = [lerp(q[0], x, w), lerp(q[1], y, w), lerp(q[2], z, w)];
      };
      switch (a.name) {
        case 'wave':
          set('rightUpperArm', 0, 0, -0.25);
          set('rightLowerArm', 0, 0, -1.2 + Math.sin(a.t * 12) * 0.35);
          set('head', pose.head[0], pose.head[1], 0.12);
          expr.happy = w; expr.aa = w * 0.3;
          break;
        case 'jump':
          offsetY = Math.sin(Math.PI * Math.min(1, p * 1.2)) * 0.12;
          set('leftUpperArm', 0, 0, 0.9);
          set('rightUpperArm', 0, 0, -0.9);
          set('leftLowerArm', 0, 0, 0.6);
          set('rightLowerArm', 0, 0, -0.6);
          expr.happy = w;
          break;
        case 'tilt':
          set('head', 0, 0, 0.3);
          set('neck', 0, 0, 0.1);
          expr.surprised = w * 0.6; expr.aa = w * 0.2;
          break;
        case 'lookaround':
          set('head', 0.05, Math.sin(p * Math.PI * 2) * 0.6, 0);
          break;
        case 'stretch':
          set('leftUpperArm', 0, 0, 1.25);
          set('rightUpperArm', 0, 0, -1.25);
          set('spine', -0.1, 0, 0);
          expr.relaxed = w;
          break;
        case 'sway':
          set('hips', 0, 0, Math.sin(p * Math.PI * 4) * 0.06);
          set('head', pose.head[0], pose.head[1], Math.sin(p * Math.PI * 4) * -0.15);
          expr.happy = w * 0.5;
          break;
      }
      if (a.t >= a.duration) this.action = null;
    }

    for (const [name, r] of Object.entries(pose)) {
      if (B[name]) B[name].rotation.set(r[0], r[1], r[2]);
    }
    this.vrm.scene.position.y = offsetY;

    // Kedip (tidak berkedip saat sedang tersenyum lebar)
    expr.blink = expr.happy > 0.5 ? 0 : this.blinker.update(dt);
    const em = this.vrm.expressionManager;
    if (em) for (const k of EXPRESSIONS) em.setValue(k, expr[k]);

    // Mata melirik ke arah kursor
    const head = this.headWorld;
    this.lookTarget.position.set(head.x + look.x * 0.8, head.y - look.y * 0.5, head.z + 1.2);

    this.vrm.update(dt);
  }

  dispose() {
    VRMUtils.deepDispose(this.vrm.scene);
  }
}
