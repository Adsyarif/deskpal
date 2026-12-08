import { describe, expect, it } from "vitest";
import { StateMachine, type CharState, type StateSpec } from "./state_machine";

const full: Partial<Record<CharState, StateSpec>> = {
  idle: { loop: true },
  walk: { loop: true },
  talk: { loop: false, duration_ms: 1000 },
  alert: { loop: false, duration_ms: 1000 },
  happy: { loop: false, duration_ms: 500 },
  sleep: { loop: true },
  drag: { loop: true },
};

describe("StateMachine", () => {
  it("non-loop state returns to fallback after its duration", () => {
    const m = new StateMachine(full);
    m.play("talk", 0);
    m.tick(999);
    expect(m.state).toBe("talk");
    m.tick(1000);
    expect(m.state).toBe("idle");
  });

  it("missing state resolves to fallback", () => {
    const m = new StateMachine({ idle: { loop: true } });
    m.play("alert", 0);
    expect(m.state).toBe("idle");
  });

  it("drag blocks other states and ends with happy", () => {
    const m = new StateMachine(full);
    m.startDrag(0);
    m.play("alert", 10);
    expect(m.state).toBe("drag");
    m.endDrag(20);
    expect(m.state).toBe("happy");
    m.tick(520);
    expect(m.state).toBe("idle");
  });

  it("sleeps when idle, alert wakes, then returns to sleep", () => {
    const m = new StateMachine(full);
    m.play("sleep", 0);
    expect(m.state).toBe("sleep");
    m.play("alert", 5);
    expect(m.state).toBe("alert");
    m.tick(1005);
    expect(m.state).toBe("sleep");
    m.play("idle", 2000);
    expect(m.state).toBe("idle");
  });

  it("going idle does not cut a one-shot short", () => {
    const m = new StateMachine(full);
    m.play("talk", 0);
    m.play("sleep", 100);
    expect(m.state).toBe("talk");
    m.tick(1000);
    expect(m.state).toBe("sleep");
  });
});
