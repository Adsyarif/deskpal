// Generates the built-in "pal_classic" sprite pack (SVG sheet + manifest).
// Run: node scripts/gen-pal-sprite.mjs
import { mkdirSync, writeFileSync } from "node:fs";

const FW = 128, FH = 128, COLS = 4;
const STATES = ["idle", "walk", "talk", "alert", "happy", "sleep", "drag"];
const BODY = "#8fd3ff", OUTLINE = "#2b5d7a", CHEEK = "#ff9db5";

function frame(state, f) {
  let dx = 0, dy = 0, sx = 1, sy = 1, eyes = "open", mouth = "smile", extra = "";
  switch (state) {
    case "idle": dy = [0, -2, -3, -2][f]; if (f === 3) eyes = "blink"; break;
    case "walk": dx = [-3, 0, 3, 0][f]; dy = [0, -4, 0, -4][f]; sy = [1, 0.96, 1, 0.96][f]; break;
    case "talk": dy = [0, -1, 0, -1][f]; mouth = f % 2 ? "open" : "smile"; break;
    case "alert": dx = [-2, 2, -2, 2][f]; eyes = "wide"; mouth = "o";
      extra = `<text x="96" y="30" font-size="30" font-weight="bold" fill="#e84a4a" font-family="sans-serif">!</text>`; break;
    case "happy": dy = [0, -8, -12, -8][f]; eyes = "happy"; mouth = "open"; break;
    case "sleep": dy = [0, 1, 2, 1][f]; eyes = "closed"; mouth = "flat";
      extra = `<text x="${84 + f * 3}" y="${36 - f * 5}" font-size="${14 + f * 2}" fill="${OUTLINE}" font-family="sans-serif">z</text>`; break;
    case "drag": sy = 1.12; sx = 0.92; dy = -6; eyes = "wide"; mouth = "o"; break;
  }
  const cx = 64 + dx, base = 120 + dy; // feet anchor
  const rx = 40 * sx, ry = 38 * sy, cy = base - ry;
  const ey = cy - 6, el = cx - 14, er = cx + 14;
  const eye = (x) => ({
    open: `<ellipse cx="${x}" cy="${ey}" rx="4" ry="6" fill="${OUTLINE}"/>`,
    wide: `<circle cx="${x}" cy="${ey}" r="7" fill="#fff" stroke="${OUTLINE}" stroke-width="2"/><circle cx="${x}" cy="${ey}" r="3" fill="${OUTLINE}"/>`,
    blink: `<path d="M${x - 5} ${ey} h10" stroke="${OUTLINE}" stroke-width="3" stroke-linecap="round"/>`,
    closed: `<path d="M${x - 5} ${ey} q5 4 10 0" stroke="${OUTLINE}" stroke-width="3" fill="none" stroke-linecap="round"/>`,
    happy: `<path d="M${x - 5} ${ey + 2} q5 -7 10 0" stroke="${OUTLINE}" stroke-width="3" fill="none" stroke-linecap="round"/>`,
  })[eyes];
  const my = cy + 12;
  const m = {
    smile: `<path d="M${cx - 7} ${my} q7 6 14 0" stroke="${OUTLINE}" stroke-width="3" fill="none" stroke-linecap="round"/>`,
    open: `<ellipse cx="${cx}" cy="${my + 2}" rx="7" ry="6" fill="#c0392b" stroke="${OUTLINE}" stroke-width="2"/>`,
    o: `<circle cx="${cx}" cy="${my + 2}" r="4" fill="${OUTLINE}"/>`,
    flat: `<path d="M${cx - 5} ${my} h10" stroke="${OUTLINE}" stroke-width="3" stroke-linecap="round"/>`,
  }[mouth];
  return `<ellipse cx="${cx}" cy="${base - 2}" rx="${rx * 0.8}" ry="4" fill="#000" opacity="0.15"/>
<ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${ry}" fill="${BODY}" stroke="${OUTLINE}" stroke-width="3"/>
<ellipse cx="${cx - 12}" cy="${cy - ry + 12}" rx="10" ry="6" fill="#fff" opacity="0.5"/>
${eye(el)}${eye(er)}
<ellipse cx="${el - 6}" cy="${ey + 10}" rx="6" ry="3.5" fill="${CHEEK}" opacity="0.7"/>
<ellipse cx="${er + 6}" cy="${ey + 10}" rx="6" ry="3.5" fill="${CHEEK}" opacity="0.7"/>
${m}${extra}`;
}

let body = "";
STATES.forEach((s, row) => {
  for (let f = 0; f < COLS; f++) {
    body += `<g transform="translate(${f * FW} ${row * FH})">${frame(s, f)}</g>\n`;
  }
});
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${FW * COLS}" height="${FH * STATES.length}" viewBox="0 0 ${FW * COLS} ${FH * STATES.length}">\n${body}</svg>\n`;

const anim = { idle: [4, true], walk: [8, true], talk: [6, false, 3000], alert: [10, false, 3000], happy: [8, false, 1500], sleep: [2, true], drag: [4, true] };
const manifest = {
  manifest_version: 2,
  id: "pal_classic",
  name: "Pal",
  renderer: "sprite",
  sprite: { image: "sheet.svg", frame_width: FW, frame_height: FH, columns: COLS },
  states: Object.fromEntries(STATES.map((s, row) => {
    const [fps, loop, duration_ms] = anim[s];
    return [s, { row, frames: COLS, fps, loop, ...(duration_ms ? { duration_ms } : {}) }];
  })),
  fallback_state: "idle",
  anchor: { x: 64, y: 120 },
  bubble_offset: { x: 0, y: -4 },
  floor_mode: "ground",
  capabilities: { can_walk: true, has_expressions: false, has_voice: false, can_sit_on_window: false },
};

const dir = new URL("../public/packs/pal_classic/", import.meta.url);
mkdirSync(dir, { recursive: true });
writeFileSync(new URL("sheet.svg", dir), svg);
writeFileSync(new URL("manifest.json", dir), JSON.stringify(manifest, null, 2) + "\n");
console.log("wrote", dir.pathname);
