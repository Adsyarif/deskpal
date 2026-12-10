<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { commands, events, type Settings, type SettingsPatch_Deserialize, type Task, type WellbeingRule } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { createLocale } from "../shared/locale.svelte";
  import { t, type Key } from "../shared/i18n";
  import Backup from "./Backup.svelte";
  import Builders from "./Builders.svelte";
  import Packs from "./Packs.svelte";
  import Hotkeys from "./Hotkeys.svelte";

  const locale = createLocale();
  const dl = $derived(locale.current === "id" ? "id-ID" : "en-US");

  let tab = $state<"general" | "builders" | "packs" | "hotkeys" | "backup">(
    new URLSearchParams(location.search).get("tab") === "hotkeys" ? "hotkeys" : "general",
  );

  let settings = $state<Settings | null>(null);
  let rules = $state<WellbeingRule[]>([]);
  let tasks = $state<Task[]>([]);
  let error = $state("");

  let snoozedUntil = $derived.by(() => {
    const d = settings?.snooze_until ? new Date(settings.snooze_until) : null;
    return d && d.getTime() > Date.now() ? d : null;
  });

  let update = $state<Update | null>(null);
  let updateStatus = $state<"" | "checking" | "none" | "installing">("");

  async function checkUpdate() {
    updateStatus = "checking";
    try {
      update = await check();
      error = "";
      updateStatus = update ? "" : "none";
    } catch (e) {
      error = describeError(e);
      updateStatus = "";
    }
  }

  async function installUpdate() {
    if (!update) return;
    updateStatus = "installing";
    try {
      await update.downloadAndInstall();
    } catch (e) {
      error = describeError(e);
      updateStatus = "";
      return;
    }
    await relaunch();
  }

  let title = $state("");
  let deadline = $state("");

  /** Runs a command; shows its error instead of throwing. */
  async function unwrap<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      const v = await p;
      error = "";
      return v;
    } catch (e) {
      error = describeError(e);
      return undefined;
    }
  }

  async function refresh() {
    settings = (await unwrap(commands.getSettings())) ?? settings;
    rules = (await unwrap(commands.listWellbeingRules())) ?? rules;
    tasks = (await unwrap(commands.listTasks())) ?? tasks;
  }

  async function setSetting(patch: SettingsPatch_Deserialize) {
    settings = (await unwrap(commands.setSettings(patch))) ?? settings;
  }

  async function toggleRule(rule: WellbeingRule) {
    const { id, kind: _kind, ...update } = rule;
    await unwrap(commands.updateWellbeingRule(id, { ...update, enabled: !rule.enabled }));
    await refresh();
  }

  async function addTask(e: SubmitEvent) {
    e.preventDefault();
    const created = await unwrap(
      commands.createTask({
        title,
        body: "",
        color: null,
        tags: [],
        start_at: null,
        deadline: deadline ? new Date(deadline).toISOString() : null,
        board_x: null,
        board_y: null,
      }),
    );
    if (created) {
      title = "";
      deadline = "";
      await refresh();
    }
  }

  async function complete(id: string) {
    await unwrap(commands.completeTask(id));
    await refresh();
  }

  onMount(() => {
    refresh();
    const unlisten = events.domainEventMsg.listen((e) => {
      if (e.payload.type === "setting_changed") refresh();
    });
    // Tray "hotkey conflict" item jumps straight to the Hotkeys tab.
    const unlistenTab = listen<"hotkeys">("settings-tab", (e) => (tab = e.payload));
    return () => {
      void unlisten.then((f) => f());
      void unlistenTab.then((f) => f());
    };
  });
</script>

<main>
  <h1>{t(locale.current, "settings.title")}</h1>
  <p>
    <button onclick={() => unwrap(commands.openWindow("board"))}>{t(locale.current, "settings.open_board")}</button>
    <button onclick={() => unwrap(commands.openWindow("onboarding"))}>{t(locale.current, "settings.onboarding")}</button>
  </p>
  <p class="tabs">
    <button class:active={tab === "general"} aria-pressed={tab === "general"} onclick={() => (tab = "general")}>{t(locale.current, "settings.tab.general")}</button>
    <button class:active={tab === "builders"} aria-pressed={tab === "builders"} onclick={() => (tab = "builders")}>{t(locale.current, "settings.tab.builders")}</button>
    <button class:active={tab === "packs"} aria-pressed={tab === "packs"} onclick={() => (tab = "packs")}>{t(locale.current, "settings.tab.packs")}</button>
    <button class:active={tab === "hotkeys"} aria-pressed={tab === "hotkeys"} onclick={() => (tab = "hotkeys")}>{t(locale.current, "settings.tab.hotkeys")}</button>
    <button class:active={tab === "backup"} aria-pressed={tab === "backup"} onclick={() => (tab = "backup")}>{t(locale.current, "settings.tab.backup")}</button>
  </p>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if tab === "general"}

  <section>
    <h2>{t(locale.current, "settings.heading")}</h2>
    {#if settings}
      <label>
        {t(locale.current, "settings.language")}
        <select value={settings.locale} onchange={(e) => setSetting({ locale: e.currentTarget.value as "en" | "id" })}>
          <option value="en">{t(locale.current, "settings.language.en")}</option>
          <option value="id">{t(locale.current, "settings.language.id")}</option>
        </select>
      </label>
      <label>
        <input type="checkbox" checked={settings.global_mute} onchange={(e) => setSetting({ global_mute: e.currentTarget.checked })} />
        {t(locale.current, "settings.mute_all")}
      </label>
      {#if snoozedUntil}
        <p>
          {t(locale.current, "settings.snoozed_until", { time: snoozedUntil.toLocaleTimeString(dl, { hour: "2-digit", minute: "2-digit" }) })}
          <button onclick={() => setSetting({ clear_snooze: true })}>{t(locale.current, "settings.resume")}</button>
        </p>
      {/if}
      <label>
        {t(locale.current, "settings.master_volume")}
        <input type="range" min="0" max="1" step="0.05" value={settings.master_volume} onchange={(e) => setSetting({ master_volume: Number(e.currentTarget.value) })} />
      </label>
      <label>
        {t(locale.current, "settings.audio_mode")}
        <select value={settings.audio_mode} onchange={(e) => setSetting({ audio_mode: e.currentTarget.value as "sequential" | "overlap" })}>
          <option value="sequential">{t(locale.current, "settings.audio_sequential")}</option>
          <option value="overlap">{t(locale.current, "settings.audio_overlap")}</option>
        </select>
      </label>
      <p aria-live="polite">
        {#if update}
          <button onclick={installUpdate} disabled={updateStatus === "installing"}>{t(locale.current, "settings.update_install", { version: update.version })}</button>
        {:else}
          <button onclick={checkUpdate} disabled={updateStatus === "checking"}>{t(locale.current, "settings.update_check")}</button>
        {/if}
        {#if updateStatus === "checking"}{t(locale.current, "settings.update_checking")}
        {:else if updateStatus === "none"}{t(locale.current, "settings.update_none")}
        {:else if updateStatus === "installing"}{t(locale.current, "settings.update_installing")}{/if}
      </p>
    {/if}
  </section>

  <section>
    <h2>{t(locale.current, "settings.wellbeing")}</h2>
    <ul>
      {#each rules as rule (rule.id)}
        <li>
          <label>
            <input type="checkbox" checked={rule.enabled} onchange={() => toggleRule(rule)} />
            {t(locale.current, "settings.rule", { kind: t(locale.current, `settings.kind.${rule.kind}` as Key), minutes: rule.interval_minutes, from: rule.active_from, to: rule.active_to })}
          </label>
        </li>
      {/each}
    </ul>
  </section>

  <section>
    <h2>{t(locale.current, "settings.tasks")}</h2>
    <form onsubmit={addTask}>
      <input placeholder={t(locale.current, "settings.task_title")} bind:value={title} maxlength="200" required aria-label={t(locale.current, "settings.task_title")} />
      <input type="datetime-local" bind:value={deadline} aria-label={t(locale.current, "settings.deadline")} />
      <button type="submit">{t(locale.current, "settings.add")}</button>
    </form>
    <ul>
      {#each tasks as task (task.id)}
        <li class:done={task.status === "done"}>
          <span class="swatch" style:background={task.color}></span>
          {task.title}
          {#if task.deadline}<small>{t(locale.current, "settings.due", { when: new Date(task.deadline).toLocaleString(dl) })}</small>{/if}
          {#if task.status === "open"}<button onclick={() => complete(task.id)}>{t(locale.current, "settings.done")}</button>{/if}
        </li>
      {/each}
    </ul>
  </section>
  {:else if tab === "builders"}
    <Builders />
  {:else if tab === "packs"}
    <Packs />
  {:else if tab === "hotkeys"}
    <Hotkeys />
  {:else}
    <Backup />
  {/if}
</main>

<style>
  main { max-width: 680px; margin: 0 auto; padding: var(--space-4) var(--space-6); }
  section { margin-top: 1.25rem; }
  label { display: block; margin: 0.35rem 0; }
  ul { padding-left: 1rem; }
  li { margin: 0.3rem 0; }
  .done { opacity: 0.5; text-decoration: line-through; }
  .swatch { display: inline-block; width: 0.8em; height: 0.8em; border-radius: 2px; vertical-align: middle; }
  .error { color: var(--danger); }
  .tabs { display: flex; gap: var(--space-2); flex-wrap: wrap; }
  .active { font-weight: bold; text-decoration: underline; text-underline-offset: 4px; }
  small { color: var(--text-muted); margin-left: 0.5rem; }
</style>
