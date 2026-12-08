import { commands, events } from "./bindings";
import type { Locale } from "./i18n";

/** Reactive locale: loads settings.locale once, then follows `SettingChanged` for `locale` or `*`. Call from a component's init. */
export function createLocale() {
  let current = $state<Locale>("en");
  const load = () =>
    commands
      .getSettings()
      .then((s) => (current = s.locale))
      .catch(() => {});
  void load();
  const unlisten = events.domainEventMsg.listen((e) => {
    if (e.payload.type === "setting_changed" && (e.payload.key === "locale" || e.payload.key === "*")) void load();
  });
  $effect(() => () => void unlisten.then((f) => f()));
  return {
    get current() {
      return current;
    },
  };
}
