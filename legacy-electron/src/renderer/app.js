// Tampilan utama: menggambar karakter 3D, membuat area kosong tembus klik,
// menangani drag, klik, dan balon ucapan.
import * as THREE from 'three';
import { Mochi } from './mochi.js';
import { loadVRM } from './vrmAvatar.js';
import { pick } from './anim.js';

const mate = window.mate;
const bubble = document.getElementById('bubble');

// ---- Scene dasar ----
const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, preserveDrawingBuffer: true });
renderer.setPixelRatio(window.devicePixelRatio);
renderer.setSize(window.innerWidth, window.innerHeight);
renderer.setClearColor(0x000000, 0);
renderer.outputColorSpace = THREE.SRGBColorSpace;
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(30, window.innerWidth / window.innerHeight, 0.1, 50);
scene.add(new THREE.AmbientLight(0xffffff, 1.4));
const sun = new THREE.DirectionalLight(0xffffff, 2.2);
sun.position.set(1, 2, 3);
scene.add(sun);

let avatar = null;

function setAvatar(a) {
  if (avatar) { scene.remove(avatar.object3D); avatar.dispose(); }
  avatar = a;
  scene.add(a.object3D);
  frameCamera();
}

// Arahkan kamera agar seluruh badan terlihat, kaki di bawah, ada ruang untuk balon ucapan di atas.
function frameCamera() {
  if (!avatar) return;
  const { height, width, centerY } = avatar.fit;
  const aspect = window.innerWidth / window.innerHeight;
  const halfH = Math.max(height / 2, width / 2 / aspect) * 1.18;
  const dist = halfH / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
  // Kaki karakter diletakkan dekat tepi bawah jendela
  const y = centerY - height / 2 + halfH * 0.94;
  camera.aspect = aspect;
  camera.position.set(0, y, dist);
  camera.lookAt(0, y, 0);
  camera.updateProjectionMatrix();
}

window.addEventListener('resize', () => {
  renderer.setSize(window.innerWidth, window.innerHeight);
  frameCamera();
});

// ---- Model ----
setAvatar(new Mochi());

mate.onLoadModel(async ({ name, data }) => {
  try {
    const buf = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
    setAvatar(await loadVRM(buf));
    say('Halo! Aku ' + name.replace(/\.vrm$/i, '') + ' ✨');
  } catch (e) {
    console.error(e);
    mate.modelError(String(e && e.message ? e.message : e));
    setAvatar(new Mochi());
  }
});
mate.onUseBuiltIn(() => { setAvatar(new Mochi()); say('Mochi kembali! 🌱'); });

// ---- Balon ucapan ----
let bubbleTimer = null;
function say(text, ms = 2500) {
  bubble.textContent = text;
  bubble.classList.add('show');
  clearTimeout(bubbleTimer);
  bubbleTimer = setTimeout(() => bubble.classList.remove('show'), ms);
}
const CLICK_LINES = [
  'Hai! 👋', 'Semangat kerjanya!', 'Jangan lupa minum air ya~ 💧', 'Hehe, geli!',
  'Ada yang bisa kubantu?', 'Aku di sini menemanimu 😊', 'Sudah makan belum?', 'Wah!',
];
// Pengingat istirahat setiap 45 menit
setInterval(() => { say('Sudah 45 menit nih. Istirahat sebentar yuk! 🧘', 6000); avatar?.react(); }, 45 * 60 * 1000);

// ---- Kursor & tembus klik ----
// Jendela tembus klik di area transparan. Kita baca transparansi piksel di bawah kursor:
// kalau ada karakter di situ, jendela menerima klik; kalau kosong, klik diteruskan ke jendela di bawahnya.
const mouse = { x: -1, y: -1 };
const look = { x: 0, y: 0 };
let clickThrough = true;
let dragging = false;
let pressed = null;

function setClickThrough(v) {
  if (v === clickThrough) return;
  clickThrough = v;
  mate.setClickThrough(v);
}

mate.onCursor((c) => {
  mouse.x = c.x; mouse.y = c.y;
  // Arah lirikan dihitung dari posisi kepala karakter di layar
  if (avatar) {
    const p = avatar.headWorld.project(camera);
    const hx = (p.x + 1) / 2 * c.w;
    const hy = (1 - p.y) / 2 * c.h;
    look.x = Math.tanh((c.x - hx) / 350);
    look.y = Math.tanh((c.y - hy) / 350);
  }
});
window.addEventListener('mousemove', (e) => { mouse.x = e.clientX; mouse.y = e.clientY; });
window.addEventListener('mouseleave', () => { if (!dragging && !pressed) { mouse.x = -1; mouse.y = -1; } });

const gl = renderer.getContext();
const px = new Uint8Array(4);
function hitTest() {
  if (dragging || pressed) return true;
  if (mouse.x < 0 || mouse.y < 0 || mouse.x >= window.innerWidth || mouse.y >= window.innerHeight) return false;
  if (bubble.classList.contains('show')) {
    const r = bubble.getBoundingClientRect();
    if (mouse.x >= r.left && mouse.x <= r.right && mouse.y >= r.top && mouse.y <= r.bottom) return true;
  }
  const dpr = renderer.getPixelRatio();
  const x = Math.floor(mouse.x * dpr);
  const y = Math.floor((window.innerHeight - mouse.y) * dpr);
  gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
  return px[3] > 25;
}

// ---- Drag & klik ----
const canvas = renderer.domElement;
canvas.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  pressed = { x: e.screenX, y: e.screenY, lastX: e.screenX, lastY: e.screenY };
  canvas.setPointerCapture(e.pointerId);
});
canvas.addEventListener('pointermove', (e) => {
  if (!pressed) return;
  if (!dragging && Math.hypot(e.screenX - pressed.x, e.screenY - pressed.y) > 5) {
    dragging = true;
    avatar?.setDragging(true);
    pick([() => say('Waa~ mau dibawa ke mana? 😳'), () => say('Pelan-pelan ya!'), () => {}])();
  }
  if (dragging) {
    mate.dragMove(e.screenX - pressed.lastX, e.screenY - pressed.lastY);
    pressed.lastX = e.screenX; pressed.lastY = e.screenY;
  }
});
canvas.addEventListener('pointerup', (e) => {
  if (!pressed) return;
  canvas.releasePointerCapture(e.pointerId);
  if (dragging) {
    dragging = false;
    avatar?.setDragging(false);
  } else {
    avatar?.react();
    say(pick(CLICK_LINES));
  }
  pressed = null;
});
canvas.addEventListener('contextmenu', (e) => { e.preventDefault(); mate.showMenu(); });

// ---- Loop animasi ----
const timer = new THREE.Timer();
function loop(now) {
  timer.update(now);
  const dt = Math.min(timer.getDelta(), 0.1);
  if (avatar) avatar.update(dt, look);
  renderer.render(scene, camera);
  setClickThrough(!hitTest());
  requestAnimationFrame(loop);
}
loop();
setTimeout(() => say('Hai! Klik kanan aku untuk menu 🌸', 4000), 800);
