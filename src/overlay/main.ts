import { commands, events, type CharacterInstance, type HitMask, type HitRect } from "../shared/bindings";
import { describeError } from "../shared/errors";
import { clampPosition, placeBubble, shouldShow } from "./bubble";
import { maskForPack, masksEqual } from "./mask";
import { BUILTIN_PACK, createRenderer, loadPack, type CharacterRenderer, type PackManifest } from "./renderer";
import { serialized } from "./serialize";
import { StateMachine, isCharState } from "./state_machine";

const BUBBLE_MS = 6000;
const FRAME_MS = 83; // ~12 fps is plenty for sprite animation and keeps CPU low.

interface Pal {
  data: CharacterInstance;
  el: HTMLDivElement;
  bubble: HTMLDivElement;
  renderer: CharacterRenderer;
  mask: HitMask | null;
  sm: StateMachine;
  x: number;
  y: number;
  queue: { text: string; alert: boolean; priority: number }[];
  bubbleUntil: number;
  bubblePriority: number | null;
}

let pals: Pal[] = [];
let dragging = false;

const screenSize = () => ({ w: window.innerWidth, h: window.innerHeight });

function reportHitRegions() {
  const rects: HitRect[] = dragging
    ? [{ id: "", x: 0, y: 0, w: window.innerWidth, h: window.innerHeight, mask: null }] // keep the pointer while dragging
    : pals.map((p) => ({ id: p.data.id, x: p.x, y: p.y, w: p.renderer.width, h: p.renderer.height, mask: p.mask }));
  commands.setHitRegions(rects).catch((e) => console.error(describeError(e)));
}

function place(p: Pal) {
  p.el.style.transform = `translate(${p.x}px, ${p.y}px)`;
}

async function loadVisual(packId: string, installed: string[], scale: number) {
  const { manifest, base } = await loadPack(packId, installed);
  return { manifest, renderer: await createRenderer(manifest, base, scale) };
}

async function createPal(data: CharacterInstance, index: number, installed: string[]): Promise<Pal> {
  let v: { manifest: PackManifest; renderer: CharacterRenderer };
  try {
    v = await loadVisual(data.pack_id, installed, data.scale ?? 1);
  } catch (err) {
    console.error(`pack ${data.pack_id} failed, using ${BUILTIN_PACK}:`, err);
    v = await loadVisual(BUILTIN_PACK, [], data.scale ?? 1);
  }
  const { manifest, renderer } = v;
  const el = document.createElement("div");
  el.className = "char";
  el.appendChild(renderer.canvas);
  const bubble = document.createElement("div");
  bubble.className = "bubble";
  document.body.append(el, bubble);

  const size = { w: renderer.width, h: renderer.height };
  const px = data.pos_x ?? 0, py = data.pos_y ?? 0;
  const unplaced = px === 0 && py === 0;
  const start = unplaced
    ? { x: window.innerWidth - size.w - 40 - index * (size.w + 20), y: window.innerHeight - size.h }
    : { x: px, y: py };
  const pos = clampPosition(start.x, start.y, size, screenSize());

  const pal: Pal = {
    data,
    el,
    bubble,
    renderer,
    mask: renderer.image ? maskForPack(renderer.image, manifest) : (renderer.hitMask?.() ?? null),
    sm: new StateMachine(manifest.states, manifest.fallback_state),
    ...pos,
    queue: [],
    bubbleUntil: 0,
    bubblePriority: null,
  };
  place(pal);
  attachDrag(pal);
  return pal;
}

async function snapAndSave(p: Pal, skipSnap: boolean) {
  if (!skipSnap) {
    try {
      const size = { w: p.renderer.width, h: p.renderer.height };
      const hit = await commands.snapPosition({ x: p.x, y: p.y, w: size.w, h: size.h });
      if (hit) {
        Object.assign(p, clampPosition(hit.x ?? p.x, hit.y ?? p.y, size, screenSize()));
        p.el.style.transition = "transform 120ms";
        place(p);
        setTimeout(() => (p.el.style.transition = ""), 140);
        reportHitRegions();
      }
    } catch (err) {
      console.error(describeError(err)); // character stays where it was dropped
    }
  }
  commands
    .updateCharacterPosition({ id: p.data.id, pos_x: p.x, pos_y: p.y, monitor_id: p.data.monitor_id })
    .catch((err) => console.error(describeError(err)));
}

function attachDrag(p: Pal) {
  let offX = 0, offY = 0, moved = false;
  p.el.addEventListener("pointerdown", (e) => {
    p.el.setPointerCapture(e.pointerId);
    offX = e.clientX - p.x;
    offY = e.clientY - p.y;
    moved = false;
    dragging = true;
    p.el.classList.add("dragging");
    p.sm.startDrag(performance.now());
    reportHitRegions();
  });
  p.el.addEventListener("pointermove", (e) => {
    if (!p.el.hasPointerCapture(e.pointerId)) return;
    moved = true;
    Object.assign(p, clampPosition(e.clientX - offX, e.clientY - offY, { w: p.renderer.width, h: p.renderer.height }, screenSize()));
    place(p);
  });
  const end = (e: PointerEvent) => {
    if (!p.el.hasPointerCapture(e.pointerId)) return;
    p.el.releasePointerCapture(e.pointerId);
    dragging = false;
    p.el.classList.remove("dragging");
    p.sm.endDrag(performance.now());
    reportHitRegions();
    if (moved) void snapAndSave(p, e.altKey);
  };
  p.el.addEventListener("pointerup", end);
  p.el.addEventListener("pointercancel", end);
}

function updateBubble(p: Pal, now: number) {
  if (now < p.bubbleUntil) return;
  const next = p.queue.shift();
  if (!next) {
    p.bubble.classList.remove("show");
    p.bubblePriority = null;
    return;
  }
  p.bubble.textContent = next.text;
  p.bubble.classList.toggle("alert", next.alert);
  const pos = placeBubble(
    { x: p.x, y: p.y, w: p.renderer.width, h: p.renderer.height },
    { w: p.bubble.offsetWidth, h: p.bubble.offsetHeight },
    screenSize(),
  );
  p.bubble.style.transform = `translate(${pos.x}px, ${pos.y}px)`;
  p.bubble.classList.add("show");
  p.bubbleUntil = now + BUBBLE_MS;
  p.bubblePriority = next.priority;
}

function frame() {
  const now = performance.now();
  for (const p of pals) {
    p.sm.tick(now);
    p.renderer.play(p.sm.state, now);
    p.renderer.draw(now);
    updateBubble(p, now);
  }
}

// shortcut: mask sampled once per second, so fast limbs can briefly click through; sample per frame if users notice.
function refreshMasks() {
  let changed = false;
  for (const p of pals) {
    if (!p.renderer.hitMask) continue;
    const next = p.renderer.hitMask();
    if (masksEqual(p.mask, next)) continue;
    p.mask = next;
    changed = true;
  }
  if (changed) reportHitRegions();
}

const load = serialized(loadOnce);

async function loadOnce() {
  for (const p of pals) {
    p.renderer.dispose();
    p.el.remove();
    p.bubble.remove();
  }
  pals = [];
  const chars = (await commands.getCharacterInstances()).filter((c) => c.is_visible);
  let installed: string[] = [];
  try {
    installed = (await commands.listPacks()).map((p) => p.id);
  } catch (err) {
    console.error(describeError(err)); // every character falls back to the built-in pack
  }
  const created = await Promise.allSettled(chars.map((c, i) => createPal(c, i, installed)));
  for (const r of created) {
    if (r.status === "fulfilled") pals.push(r.value);
    else console.error("character failed to load:", r.reason);
  }
  reportHitRegions();
}

async function main() {
  await load();
  const timers = [setInterval(frame, FRAME_MS), setInterval(refreshMasks, 1000)];
  window.addEventListener("pagehide", () => timers.forEach(clearInterval));
  await events.characterEvent.listen(({ payload }) => {
    const now = performance.now();
    for (const p of pals) {
      if (payload.character_id && payload.character_id !== p.data.id) continue;
      // A lower-priority event (e.g. social chat) must not interrupt a visible alert, not even its animation.
      if (payload.text && !shouldShow(p.bubblePriority, p.bubbleUntil, payload.priority, now)) continue;
      if (isCharState(payload.state)) p.sm.play(payload.state, now);
      if (!payload.text) continue;
      const item = { text: payload.text, alert: payload.state === "alert", priority: payload.priority };
      if (p.bubblePriority !== null && now < p.bubbleUntil && payload.priority > p.bubblePriority) {
        p.queue.unshift(item); // higher priority takes over the visible bubble now
        p.bubbleUntil = 0;
      } else p.queue.push(item);
    }
  });
  await events.domainEventMsg.listen(({ payload }) => {
    if (payload.type === "character_updated" || payload.type === "pack_changed") void load();
  });
  window.addEventListener("resize", () => {
    for (const p of pals) {
      Object.assign(p, clampPosition(p.x, p.y, { w: p.renderer.width, h: p.renderer.height }, screenSize()));
      place(p);
    }
    reportHitRegions();
  });
}

main().catch((e) => console.error(describeError(e)));
