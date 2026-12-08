export const STATES = ["idle", "walk", "talk", "alert", "happy", "sleep", "drag"] as const;
export type CharState = (typeof STATES)[number];

export interface StateSpec {
  loop: boolean;
  /** Non-loop states return to the fallback after this long. */
  duration_ms?: number;
}

export function isCharState(s: string): s is CharState {
  return (STATES as readonly string[]).includes(s);
}

/**
 * 7-state character machine. Rules:
 * - a state the pack lacks resolves to `fallback`, then `idle`;
 * - non-loop states expire back to `fallback` (or `sleep` if the user went idle meanwhile);
 * - `drag` wins over everything until `endDrag`, which plays `happy`;
 * - while sleeping only alerts/talk/drag wake the character.
 */
export class StateMachine {
  state: CharState = "idle";
  private until = Infinity;
  private asleep = false;

  constructor(
    private specs: Partial<Record<CharState, StateSpec>>,
    private fallback: CharState = "idle",
  ) {}

  private resolve(s: CharState): CharState {
    if (this.specs[s]) return s;
    return this.specs[this.fallback] ? this.fallback : "idle";
  }

  private enter(s: CharState, now: number) {
    this.state = this.resolve(s);
    const spec = this.specs[this.state];
    this.until = spec && !spec.loop ? now + (spec.duration_ms ?? 2000) : Infinity;
  }

  private rest(now: number) {
    this.enter(this.asleep ? "sleep" : this.fallback, now);
  }

  play(s: CharState, now: number) {
    if (this.state === "drag") return;
    if (s === "sleep" || s === "idle") {
      this.asleep = s === "sleep";
      // Don't cut a running one-shot animation short.
      if (this.until === Infinity) this.rest(now);
      return;
    }
    if (s === "drag") return this.startDrag(now);
    this.enter(s, now);
  }

  startDrag(now: number) {
    this.enter("drag", now);
  }

  endDrag(now: number) {
    if (this.state !== "drag") return;
    this.asleep = false;
    this.enter("happy", now);
  }

  tick(now: number) {
    if (now >= this.until) this.rest(now);
  }
}
