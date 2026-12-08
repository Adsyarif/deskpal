export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * Places a speech bubble centered above the character box, flipping
 * below when there is no room on top and clamping inside the screen horizontally.
 */
export function placeBubble(
  char: Box,
  bubble: { w: number; h: number },
  screen: { w: number; h: number },
  gap = 8,
): { x: number; y: number; below: boolean } {
  let y = char.y - bubble.h - gap;
  const below = y < 0;
  if (below) y = Math.min(char.y + char.h + gap, screen.h - bubble.h);
  const x = Math.max(0, Math.min(char.x + char.w / 2 - bubble.w / 2, screen.w - bubble.w));
  return { x, y, below };
}

/** Keeps a position on screen with the character's feet resting above the floor. */
export function clampPosition(
  x: number,
  y: number,
  size: { w: number; h: number },
  screen: { w: number; h: number },
): { x: number; y: number } {
  return {
    x: Math.max(0, Math.min(x, screen.w - size.w)),
    y: Math.max(0, Math.min(y, screen.h - size.h)),
  };
}

/** A visible bubble is only replaced early by an event of equal or higher priority. */
export function shouldShow(visiblePriority: number | null, visibleUntil: number, incoming: number, now: number): boolean {
  return visiblePriority === null || now >= visibleUntil || incoming >= visiblePriority;
}
