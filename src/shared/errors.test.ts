import { describe, expect, it } from "vitest";
import { describeError, isIpcError } from "./errors";

describe("describeError", () => {
  it("prefixes validation errors with the field", () => {
    expect(describeError({ code: "validation", message: "is required", field: "title" })).toBe("title: is required");
  });
  it("uses the message when there is no field", () => {
    expect(describeError({ code: "not_found", message: "task 'x' not found", field: null })).toBe("task 'x' not found");
  });
  it("handles Error and unknown values", () => {
    expect(describeError(new Error("boom"))).toBe("boom");
    expect(describeError(42)).toBe("42");
    expect(isIpcError(null)).toBe(false);
  });
});
