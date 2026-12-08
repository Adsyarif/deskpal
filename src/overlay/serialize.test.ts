import { describe, expect, it } from "vitest";
import { serialized } from "./serialize";

describe("serialized", () => {
  it("never overlaps and coalesces a burst into one rerun", async () => {
    let active = 0, max = 0, runs = 0;
    const run = serialized(async () => {
      active++;
      max = Math.max(max, active);
      runs++;
      await new Promise((r) => setTimeout(r, 5));
      active--;
    });
    await Promise.all([run(), run(), run(), run()]);
    expect(max).toBe(1);
    expect(runs).toBe(2);
    await run();
    expect(runs).toBe(3);
  });
});
