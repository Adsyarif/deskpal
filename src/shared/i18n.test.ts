import { describe, expect, it } from "vitest";
import { dict, t, type Key } from "./i18n";

describe("i18n", () => {
  it("en and id have identical keys", () => {
    expect(Object.keys(dict.id).sort()).toEqual(Object.keys(dict.en).sort());
  });

  it("t falls back to en then key", () => {
    expect(t("id", "nope" as Key)).toBe("nope");
    const saved = dict.id["settings.language"];
    delete (dict.id as Record<string, string>)["settings.language"];
    expect(t("id", "settings.language")).toBe("Language");
    dict.id["settings.language"] = saved;
  });

  it("t interpolates vars", () => {
    dict.en["x.test" as Key] = "Hi {name}, {n} left {missing}";
    expect(t("en", "x.test" as Key, { name: "Pal", n: 3 })).toBe("Hi Pal, 3 left {missing}");
    delete (dict.en as Record<string, string>)["x.test"];
  });
});
