<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { commands, events, type CharacterInstance, type PersonaSummary } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t } from "../shared/i18n";

  const loc = createLocale();

  const ROLES = [
    { id: "role_deadline", label: "onboarding.role_deadline" },
    { id: "role_wellness", label: "onboarding.role_wellness" },
    { id: "role_admin", label: "onboarding.role_admin" },
  ] as const;

  let step = $state(0);
  let error = $state("");
  let personas = $state<PersonaSummary[]>([]);
  let pal = $state<CharacterInstance | null>(null);
  let name = $state("Pal");
  let personaId = $state("persona_cheerful");
  let roleIds = $state<string[]>(ROLES.map((r) => r.id));
  let locale = $state<"en" | "id">("en");
  let moved = $state(false);
  let taskTitle = $state("");
  let taskDeadline = $state("");

  async function run<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      const v = await p;
      error = "";
      return v;
    } catch (e) {
      error = describeError(e);
      return undefined;
    }
  }

  onMount(() => {
    void (async () => {
      personas = (await run(commands.listPersonas())) ?? [];
      pal = (await run(commands.getCharacterInstances()))?.[0] ?? null;
      if (pal) {
        name = pal.display_name;
        personaId = pal.persona_id;
        roleIds = pal.role_ids;
      }
      locale = (await run(commands.getSettings()))?.locale ?? "en";
    })();
    const unlisten = events.domainEventMsg.listen(({ payload }) => {
      if (payload.type === "character_moved") moved = true;
    });
    return () => void unlisten.then((f) => f());
  });

  async function savePal() {
    if (!pal) return;
    const ok = await run(commands.updateCharacter(pal.id, { pack_id: pal.pack_id, display_name: name, persona_id: personaId, volume: pal.volume, role_ids: roleIds }));
    const set = await run(commands.setSettings({ locale }));
    if (ok !== undefined && set) step = 2;
  }

  async function addTask(e: SubmitEvent) {
    e.preventDefault();
    const t = await run(
      commands.createTask({
        title: taskTitle,
        body: "",
        color: null,
        tags: [],
        start_at: null,
        deadline: taskDeadline ? new Date(taskDeadline).toISOString() : null,
        board_x: null,
        board_y: null,
      }),
    );
    if (t) step = 3;
  }

  async function finish() {
    if (await run(commands.setSettings({ onboarding_done: true }))) await getCurrentWindow().close();
  }
</script>

<main>
  <p class="progress" aria-live="polite">{t(loc.current, "onboarding.progress", { n: step + 1 })}</p>

  {#if step === 0}
    <h1>{t(loc.current, "onboarding.meet")}</h1>
    <p>{@html t(loc.current, "onboarding.intro", { drag: `<strong>${t(loc.current, "onboarding.drag_it")}</strong>` })}</p>
    <p class="hint" class:ok={moved}>{t(loc.current, moved ? "onboarding.moved" : "onboarding.waiting")}</p>
    <button onclick={() => (step = 1)}>{t(loc.current, moved ? "onboarding.next" : "onboarding.skip")}</button>
  {:else if step === 1}
    <h1>{t(loc.current, "onboarding.personality_jobs")}</h1>
    <label>{t(loc.current, "onboarding.name")} <input bind:value={name} maxlength="40" /></label>
    <label>
      {t(loc.current, "onboarding.language")}
      <select bind:value={locale}>
        <option value="en">English</option>
        <option value="id">Bahasa Indonesia</option>
      </select>
    </label>
    <fieldset>
      <legend>{t(loc.current, "onboarding.personality")}</legend>
      {#each personas as p (p.id)}
        <label class="opt"><input type="radio" name="persona" value={p.id} bind:group={personaId} /> <b>{p.name}</b> — {p.description}</label>
      {/each}
    </fieldset>
    <fieldset>
      <legend>{t(loc.current, "onboarding.roles")}</legend>
      {#each ROLES as r (r.id)}
        <label class="opt"><input type="checkbox" value={r.id} bind:group={roleIds} /> {t(loc.current, r.label)}</label>
      {/each}
    </fieldset>
    <button onclick={savePal} disabled={!pal}>{t(loc.current, "onboarding.next")}</button>
  {:else if step === 2}
    <h1>{t(loc.current, "onboarding.first_task")}</h1>
    <p>{t(loc.current, "onboarding.first_task_hint")}</p>
    <form onsubmit={addTask}>
      <input placeholder={t(loc.current, "onboarding.task_placeholder")} bind:value={taskTitle} maxlength="200" required aria-label={t(loc.current, "onboarding.task_title")} />
      <input type="datetime-local" bind:value={taskDeadline} aria-label={t(loc.current, "onboarding.deadline")} />
      <button type="submit">{t(loc.current, "onboarding.add_task")}</button>
    </form>
    <button class="link" onclick={() => (step = 3)}>{t(loc.current, "onboarding.skip")}</button>
  {:else}
    <h1>{t(loc.current, "onboarding.all_set")}</h1>
    <p>{@html t(loc.current, "onboarding.outro", { board: `<b>${t(loc.current, "onboarding.outro_board")}</b>`, mute: `<b>${t(loc.current, "onboarding.outro_mute")}</b>`, pause: `<b>${t(loc.current, "onboarding.outro_pause")}</b>` })}</p>
    <button onclick={finish}>{t(loc.current, "onboarding.start")}</button>
  {/if}

  {#if error}<p class="error" role="alert">{error}</p>{/if}
</main>

<style>
  :global(body) { margin: 0; font-family: "Segoe UI", system-ui, sans-serif; background: #f6fbff; color: #1d2b36; }
  main { padding: 24px 32px; display: flex; flex-direction: column; gap: 12px; }
  h1 { margin: 0; font-size: 22px; }
  .progress { margin: 0; color: #6a7b88; font-size: 13px; }
  label { display: flex; gap: 8px; align-items: center; }
  .opt { align-items: flex-start; margin: 4px 0; }
  fieldset { border: 1px solid #cfdde8; border-radius: 8px; }
  form { display: flex; gap: 8px; flex-wrap: wrap; }
  form input:first-child { flex: 1; min-width: 200px; }
  button { align-self: flex-start; padding: 6px 16px; }
  .link { background: none; border: none; color: #2b6cb0; text-decoration: underline; cursor: pointer; padding: 0; }
  .hint { color: #6a7b88; }
  .hint.ok { color: #23803b; font-weight: 600; }
  .error { color: #b3261e; }
</style>
