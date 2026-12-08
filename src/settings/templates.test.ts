import { describe, expect, it } from "vitest";
import { linesToVariants, variantsToLines } from "./templates";

describe("templates", () => {
  it("splits, trims and drops empties", () => {
    expect(linesToVariants("  a \n\n b\n")).toEqual(["a", "b"]);
  });
  it("round-trips", () => {
    expect(linesToVariants(variantsToLines(["a", "b"]))).toEqual(["a", "b"]);
    expect(variantsToLines(["a", "b"])).toBe("a\nb");
  });
});
