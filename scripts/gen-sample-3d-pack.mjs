// Generates samples/box_buddy/{manifest.json,box_buddy.glb} and samples/box_buddy.zip.
// No dependencies: the GLB and the zip (stored entries) are written by hand. Needs Node >= 22.2 for zlib.crc32.
import { mkdirSync, writeFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";

const f32 = (a) => Buffer.from(new Float32Array(a).buffer);
const u16 = (a) => Buffer.from(new Uint16Array(a).buffer);
const pad4 = (b, fill = 0) => Buffer.concat([b, Buffer.alloc((4 - (b.length % 4)) % 4, fill)]);

// 8-vertex box, 1 unit wide, standing on y = 0; per-vertex colors.
const pos = [], col = [];
for (let i = 0; i < 8; i++) {
  const x = i & 1 ? 0.5 : -0.5, y = i & 2 ? 1 : 0, z = i & 4 ? 0.5 : -0.5;
  pos.push(x, y, z);
  col.push(0.3 + 0.6 * (i & 1), 0.4 + 0.5 * ((i >> 1) & 1), 0.9 - 0.5 * ((i >> 2) & 1));
}
// prettier-ignore
const idx = [0,2,1, 1,2,3, 4,5,6, 5,7,6, 0,1,4, 1,5,4, 2,6,3, 3,6,7, 0,4,2, 2,4,6, 1,3,5, 3,7,5];
const n = 9;
const idleT = [], idleR = [];
for (let i = 0; i < n; i++) {
  const a = (i / (n - 1)) * Math.PI; // quaternion angle/2: full turn over 4 s
  idleT.push((i / (n - 1)) * 4);
  idleR.push(0, Math.sin(a), 0, Math.cos(a));
}
const happyT = [0, 0.25, 0.5, 0.75, 1];
const happyS = [1, 1, 1, 1.1, 0.85, 1.1, 1, 1, 1, 1.1, 0.85, 1.1, 1, 1, 1];

// 2x2 RGBA PNG (zlib-deflated, filter 0), embedded as an image so QA exercises the texture path.
const png = (() => {
  const ck = (t, d) => {
    const h = Buffer.alloc(8), c = Buffer.alloc(4);
    h.writeUInt32BE(d.length, 0);
    h.write(t, 4, "ascii");
    c.writeUInt32BE(crc32(Buffer.concat([h.subarray(4), d])), 0);
    return Buffer.concat([h, d, c]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(2, 0);
  ihdr.writeUInt32BE(2, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const px = [255,255,255,255, 200,220,255,255, 200,220,255,255, 255,255,255,255];
  const raw = Buffer.concat([0, 1].map((r) => Buffer.from([0, ...px.slice(r * 8, r * 8 + 8)])));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), ck("IHDR", ihdr), ck("IDAT", deflateSync(raw)), ck("IEND", Buffer.alloc(0))]);
})();
const uv = [];
for (let i = 0; i < 8; i++) uv.push(i & 1, (i >> 1) & 1);

const parts = [f32(pos), f32(col), u16(idx), f32(idleT), f32(idleR), f32(happyT), f32(happyS), f32(uv), png].map((b) => pad4(b));
const bufferViews = [];
let off = 0;
for (const p of parts) {
  bufferViews.push({ buffer: 0, byteOffset: off, byteLength: p.length });
  off += p.length;
}
bufferViews[0].target = bufferViews[1].target = 34962;
bufferViews[2].target = 34963;
bufferViews[2].byteLength = idx.length * 2;
bufferViews[7].target = 34962;
bufferViews[8].byteLength = png.length;

const acc = (bufferView, componentType, count, type, extra = {}) => ({ bufferView, componentType, count, type, ...extra });
const gltf = {
  asset: { version: "2.0", generator: "deskpal gen-sample-3d-pack" },
  scene: 0,
  scenes: [{ nodes: [0] }],
  nodes: [{ name: "Box", mesh: 0 }],
  meshes: [{ primitives: [{ attributes: { POSITION: 0, COLOR_0: 1, TEXCOORD_0: 7 }, indices: 2, material: 0 }] }],
  accessors: [
    acc(0, 5126, 8, "VEC3", { min: [-0.5, 0, -0.5], max: [0.5, 1, 0.5] }),
    acc(1, 5126, 8, "VEC3"),
    acc(2, 5123, idx.length, "SCALAR"),
    acc(3, 5126, n, "SCALAR", { min: [0], max: [4] }),
    acc(4, 5126, n, "VEC4"),
    acc(5, 5126, 5, "SCALAR", { min: [0], max: [1] }),
    acc(6, 5126, 5, "VEC3"),
    acc(7, 5126, 8, "VEC2"),
  ],
  images: [{ bufferView: 8, mimeType: "image/png" }],
  textures: [{ source: 0 }],
  materials: [{ pbrMetallicRoughness: { baseColorTexture: { index: 0 }, metallicFactor: 0 } }],
  animations: [
    { name: "Idle", samplers: [{ input: 3, output: 4, interpolation: "LINEAR" }], channels: [{ sampler: 0, target: { node: 0, path: "rotation" } }] },
    { name: "Happy", samplers: [{ input: 5, output: 6, interpolation: "LINEAR" }], channels: [{ sampler: 0, target: { node: 0, path: "scale" } }] },
  ],
  bufferViews,
  buffers: [{ byteLength: off }],
};

const json = pad4(Buffer.from(JSON.stringify(gltf)), 0x20);
const bin = Buffer.concat(parts);
const chunk = (type, data) => {
  const h = Buffer.alloc(8);
  h.writeUInt32LE(data.length, 0);
  h.write(type, 4, "ascii");
  return Buffer.concat([h, data]);
};
const body = Buffer.concat([chunk("JSON", json), chunk("BIN\0", bin)]);
const header = Buffer.alloc(12);
header.write("glTF", 0, "ascii");
header.writeUInt32LE(2, 4);
header.writeUInt32LE(12 + body.length, 8);
const glb = Buffer.concat([header, body]);

const manifest = {
  manifest_version: 2,
  id: "box_buddy",
  name: "Box Buddy",
  renderer: "gltf",
  model: { file: "box_buddy.glb", width: 160, height: 160 },
  states: { idle: { loop: true, clip: "Idle" }, happy: { loop: false, duration_ms: 2000, clip: "Happy" } },
  fallback_state: "idle",
  anchor: { x: 80, y: 160 },
  bubble_offset: { x: 0, y: -10 },
  floor_mode: "ground",
  capabilities: { can_walk: false, has_expressions: false, has_voice: false, can_sit_on_window: false },
};

/** Zip with stored (method 0) entries. */
function zip(files) {
  const locals = [], centrals = [];
  let offset = 0;
  for (const [name, data] of files) {
    const nameBuf = Buffer.from(name);
    const crc = crc32(data);
    const l = Buffer.alloc(30);
    l.writeUInt32LE(0x04034b50, 0);
    l.writeUInt16LE(20, 4);
    l.writeUInt32LE(crc, 14);
    l.writeUInt32LE(data.length, 18);
    l.writeUInt32LE(data.length, 22);
    l.writeUInt16LE(nameBuf.length, 26);
    const c = Buffer.alloc(46);
    c.writeUInt32LE(0x02014b50, 0);
    c.writeUInt16LE(20, 4);
    c.writeUInt16LE(20, 6);
    c.writeUInt32LE(crc, 16);
    c.writeUInt32LE(data.length, 20);
    c.writeUInt32LE(data.length, 24);
    c.writeUInt16LE(nameBuf.length, 28);
    c.writeUInt32LE(offset, 42);
    locals.push(l, nameBuf, data);
    centrals.push(c, nameBuf);
    offset += 30 + nameBuf.length + data.length;
  }
  const cd = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(cd.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, cd, end]);
}

const manifestBuf = Buffer.from(JSON.stringify(manifest, null, 2) + "\n");
mkdirSync("samples/box_buddy", { recursive: true });
writeFileSync("samples/box_buddy/manifest.json", manifestBuf);
writeFileSync("samples/box_buddy/box_buddy.glb", glb);
writeFileSync("samples/box_buddy.zip", zip([["manifest.json", manifestBuf], ["box_buddy.glb", glb]]));
console.log(`box_buddy.glb ${glb.length} B, box_buddy.zip written`);
