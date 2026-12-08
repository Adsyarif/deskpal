export type Locale = "en" | "id";

const en = {
  "settings.language": "Language",
  "settings.language.en": "English",
  "settings.language.id": "Bahasa Indonesia",
} as const;

export type Key = keyof typeof en;

export const dict: Record<Locale, Record<Key, string>> = {
  en,
  id: {
    "settings.language": "Bahasa",
    "settings.language.en": "English",
    "settings.language.id": "Bahasa Indonesia",
  },
};

/** Looks up `key` (fallback: en, then the key itself) and fills `{name}` placeholders. */
export function t(locale: Locale, key: Key, vars?: Record<string, string | number>): string {
  const raw = dict[locale]?.[key] ?? dict.en[key] ?? key;
  return vars ? raw.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m)) : raw;
}
