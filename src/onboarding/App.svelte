<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { commands, events, type CharacterInstance, type PersonaSummary } from "../shared/bindings";
  import { describeError } from "../shared/errors";

  const ROLES = [
    { id: "role_deadline", label: "Deadline Keeper — reminds you when tasks start, are due soon or overdue" },
    { id: "role_wellness", label: "Wellness Buddy — drink, eat, rest and move breaks" },
    { id: "role_admin", label: "Admin — daily planning prompt at 9:00" },
  ];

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
  <p class="progress" aria-live="polite">Step {step + 1} of 4</p>

  {#if step === 0}
    <h1>Meet your desk pal 👋</h1>
    <p>Your pal lives at the bottom of the screen. <strong>Drag it</strong> somewhere you like — it remembers the spot.</p>
    <p class="hint" class:ok={moved}>{moved ? "Nice, saved!" : "Waiting for you to drag the character…"}</p>
    <button onclick={() => (step = 1)}>{moved ? "Next" : "Skip"}</button>
  {:else if step === 1}
    <h1>Personality & jobs</h1>
    <label>Name <input bind:value={name} maxlength="40" /></label>
    <label>
      Language
      <select bind:value={locale}>
        <option value="en">English</option>
        <option value="id">Bahasa Indonesia</option>
      </select>
    </label>
    <fieldset>
      <legend>Personality</legend>
      {#each personas as p (p.id)}
        <label class="opt"><input type="radio" name="persona" value={p.id} bind:group={personaId} /> <b>{p.name}</b> — {p.description}</label>
      {/each}
    </fieldset>
    <fieldset>
      <legend>Roles</legend>
      {#each ROLES as r (r.id)}
        <label class="opt"><input type="checkbox" value={r.id} bind:group={roleIds} /> {r.label}</label>
      {/each}
    </fieldset>
    <button onclick={savePal} disabled={!pal}>Next</button>
  {:else if step === 2}
    <h1>Your first task</h1>
    <p>Add something you plan to do. With a deadline, your pal warns you 15 minutes before.</p>
    <form onsubmit={addTask}>
      <input placeholder="e.g. Send weekly report" bind:value={taskTitle} maxlength="200" required aria-label="Task title" />
      <input type="datetime-local" bind:value={taskDeadline} aria-label="Deadline" />
      <button type="submit">Add task</button>
    </form>
    <button class="link" onclick={() => (step = 3)}>Skip</button>
  {:else}
    <h1>All set!</h1>
    <p>DeskPal keeps running in the system tray. From there you can open the <b>board</b>, <b>mute</b>, <b>pause reminders</b>, or hide characters instantly.</p>
    <button onclick={finish}>Start</button>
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
