// "Mochi": karakter bawaan orisinal yang dibuat dari bentuk-bentuk sederhana,
// supaya aplikasi langsung bisa dipakai sebelum memuat model VRM sendiri.
import * as THREE from 'three';
import { Blinker, actionWeight, pick, rand, lerp } from './anim.js';

export class Mochi {
  constructor() {
    this.root = new THREE.Group();
    this.body = new THREE.Group();
    this.root.add(this.body);
    this.blinker = new Blinker();
    this.time = 0;
    this.action = null;
    this.dragging = false;
    this.idleTimer = rand(6, 10);

    const toon = (color) => new THREE.MeshToonMaterial({ color });
    const pink = toon(0xffc4d0);
    const dark = new THREE.MeshBasicMaterial({ color: 0x3c2a3c });
    const blush = new THREE.MeshBasicMaterial({ color: 0xff8fab, transparent: true, opacity: 0.75 });
    const green = toon(0x7fcf7a);

    // Badan bulat seperti kue mochi
    this.blob = new THREE.Mesh(new THREE.SphereGeometry(1, 48, 32), pink);
    this.blob.scale.set(1, 0.82, 0.95);
    this.blob.position.y = 0.82;
    this.body.add(this.blob);

    // Wajah: grup diputar dari pusat badan supaya fitur wajah tetap menempel di permukaan
    this.face = new THREE.Group();
    this.face.position.set(0, 0.82, 0);
    this.body.add(this.face);
    // Titik di permukaan badan (elips) untuk posisi x,y tertentu
    const onSurface = (obj, x, y, lift = 0) => {
      const z = 0.95 * Math.sqrt(Math.max(0, 1 - x * x - (y / 0.82) ** 2));
      obj.position.set(x, y, z + lift);
      obj.lookAt(new THREE.Vector3(x * 2, y * 2, (z + lift) * 2).add(new THREE.Vector3(0, 0, 0)));
    };

    const eyeGeo = new THREE.SphereGeometry(0.09, 16, 16);
    this.eyes = [-0.28, 0.28].map((x) => {
      const e = new THREE.Mesh(eyeGeo, dark);
      onSurface(e, x, 0.08);
      e.rotation.set(0, 0, 0);
      this.face.add(e);
      return e;
    });
    // Mata senang ( ^ ^ )
    const arcGeo = new THREE.TorusGeometry(0.09, 0.025, 8, 16, Math.PI);
    this.happyEyes = [-0.28, 0.28].map((x) => {
      const e = new THREE.Mesh(arcGeo, dark);
      onSurface(e, x, 0.05, 0.01);
      e.rotation.set(0, x * 0.6, 0);
      e.visible = false;
      this.face.add(e);
      return e;
    });
    // Pipi merona
    const blushGeo = new THREE.CircleGeometry(0.11, 24);
    [-0.5, 0.5].forEach((x) => {
      const b = new THREE.Mesh(blushGeo, blush);
      onSurface(b, x, -0.08, 0.01);
      b.scale.set(1, 0.55, 1);
      this.face.add(b);
    });
    // Mulut kecil
    this.mouth = new THREE.Mesh(new THREE.TorusGeometry(0.06, 0.018, 8, 16, Math.PI), dark);
    onSurface(this.mouth, 0, -0.07, 0.005);
    this.mouth.rotation.set(0, 0, Math.PI);
    this.face.add(this.mouth);

    // Tunas daun di kepala (bergoyang)
    this.sprout = new THREE.Group();
    this.sprout.position.set(0, 1.6, 0);
    this.body.add(this.sprout);
    const stem = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.035, 0.3, 8), green);
    stem.position.y = 0.15;
    this.sprout.add(stem);
    [-1, 1].forEach((s) => {
      const leaf = new THREE.Mesh(new THREE.SphereGeometry(0.16, 16, 12), green);
      leaf.scale.set(1, 0.35, 0.6);
      leaf.position.set(s * 0.15, 0.32, 0);
      leaf.rotation.z = s * 0.4;
      this.sprout.add(leaf);
    });

    // Kaki
    const footGeo = new THREE.SphereGeometry(0.2, 16, 12);
    this.feet = [-0.4, 0.4].map((x) => {
      const f = new THREE.Mesh(footGeo, pink);
      f.scale.set(1, 0.55, 1.2);
      f.position.set(x, 0.08, 0.25);
      this.root.add(f);
      return f;
    });

    this.sproutAngle = 0;
    this.sproutVel = 0;
  }

  get object3D() { return this.root; }
  // Ukuran untuk mengatur kamera: tinggi, lebar, titik tengah.
  get fit() { return { height: 2.15, width: 2.2, centerY: 1.05 }; }
  get headWorld() { return new THREE.Vector3(0, 0.9, 0.9).applyMatrix4(this.root.matrixWorld); }

  react() {
    this.action = { name: pick(['jump', 'spin', 'wiggle']), t: 0, duration: 1.1 };
  }

  setDragging(v) { this.dragging = v; }

  update(dt, look) {
    this.time += dt;
    const t = this.time;

    // Aksi santai acak sesekali
    this.idleTimer -= dt;
    if (!this.action && this.idleTimer <= 0) {
      this.action = { name: pick(['wiggle', 'hop', 'sleepy']), t: 0, duration: pick([1.2, 1.2, 3]) };
      this.idleTimer = rand(8, 16);
    }

    let jumpY = 0, spin = 0, wiggle = 0, happy = false, sleepy = 0;
    if (this.action) {
      const a = this.action;
      a.t += dt;
      const p = a.t / a.duration;
      const w = actionWeight(a.t, a.duration, 0.15);
      if (a.name === 'jump') { jumpY = Math.sin(Math.PI * Math.min(1, p * 1.3)) * 0.5; happy = true; }
      if (a.name === 'hop') { jumpY = Math.abs(Math.sin(p * Math.PI * 2)) * 0.18; }
      if (a.name === 'spin') { spin = p * Math.PI * 2; jumpY = Math.sin(Math.PI * p) * 0.25; happy = true; }
      if (a.name === 'wiggle') { wiggle = Math.sin(p * Math.PI * 6) * 0.2 * w; happy = a.duration < 1.15; }
      if (a.name === 'sleepy') { sleepy = w; }
      if (a.t >= a.duration) this.action = null;
    }

    // Bernapas / memantul pelan
    const breathe = Math.sin(t * 2.2) * 0.03;
    const drag = this.dragging ? 1 : 0;
    this.body.scale.set(1 - breathe, 1 + breathe + drag * 0.08, 1 - breathe);
    this.body.position.y = jumpY;
    this.body.rotation.z = wiggle + (this.dragging ? Math.sin(t * 6) * 0.08 : 0);
    this.root.rotation.y = spin + look.x * 0.2;

    // Kaki menjuntai saat diangkat
    this.feet.forEach((f, i) => {
      f.position.y = lerp(0.08, -0.05, drag) + jumpY * 0.8;
      f.rotation.x = drag * Math.sin(t * 8 + i * Math.PI) * 0.5;
    });

    // Mata mengikuti kursor
    this.face.rotation.set(look.y * 0.18, look.x * 0.3, 0);
    const blink = Math.max(this.blinker.update(dt), sleepy * 0.85);
    const surprised = this.dragging ? 1.35 : 1;
    this.eyes.forEach((e) => {
      e.visible = !happy;
      e.scale.set(surprised, 1.3 * Math.max(0.08, 1 - blink) * surprised, 0.35);
    });
    this.happyEyes.forEach((e) => (e.visible = happy));
    this.mouth.scale.setScalar(this.dragging ? 0.6 : happy ? 1.4 : 1);

    // Tunas daun bergoyang seperti pegas
    const target = -this.body.rotation.z * 1.5 - (jumpY > 0.05 ? 0.3 : 0) + Math.sin(t * 1.3) * 0.08;
    this.sproutVel += (target - this.sproutAngle) * 60 * dt;
    this.sproutVel *= Math.pow(0.02, dt);
    this.sproutAngle += this.sproutVel * dt;
    this.sprout.rotation.z = this.sproutAngle;
  }

  dispose() {
    this.root.traverse((o) => { if (o.geometry) o.geometry.dispose(); });
  }
}
