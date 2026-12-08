<script lang="ts">
  import { onMount } from "svelte";
  import { commands, type PersonaSummary, type RoleRule, type RoleView, type Trigger } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t as tr } from "../shared/i18n";
  import { linesToVariants, variantsToLines } from "./templates";

  // Mirrors LINE_KEYS in crates/deskpal-core/src/persona.rs.
  const LINE_KEYS = ["task_start", "task_due_soon", "task_overdue", "drink", "eat", "rest", "move", "daily_planning_prompt"];
  const LOCALES = ["en", "id"];
  const TRIGGER_TYPES: Trigger["type"][] = ["daily_at", "task_start", "task_due_soon", "task_overdue", "wellbeing_due"];

  const loc = createLocale();

  let error = $state("");
  let roles = $state<RoleView[]>([]);
  let personas = $state<PersonaSummary[]>([]);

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

  async function refresh() {
    roles = (await run(commands.listRoles())) ?? roles;
    personas = (await run(commands.listPersonas())) ?? personas;
  }
  onMount(refresh);

  // ---- roles ----
  let roleId = $state<string | null>(null);
  let roleCustom = $state(true);
  let roleName = $state("");
  let roleDesc = $state("");
  let roleRules = $state<RoleRule[]>([]);
  let roleOpen = $state(false);

  function newRole() {
    roleId = null;
    roleCustom = true;
    roleName = "";
    roleDesc = "";
    roleRules = [];
    roleOpen = true;
  }
  function editRole(r: RoleView) {
    roleId = r.id;
    roleCustom = r.is_custom;
    roleName = r.name;
    roleDesc = r.description;
    roleRules = structuredClone($state.snapshot(r.rules));
    roleOpen = true;
  }
  function setTriggerType(i: number, type: Trigger["type"]) {
    const trigger: Trigger =
      type === "daily_at" ? { type, time: "09:00" } : type === "task_due_soon" ? { type, minutes_before: 60 } : ({ type } as Trigger);
    roleRules[i] = { trigger };
  }
  async function saveRole() {
    const saved = await run(commands.saveRole(roleId, { name: roleName, description: roleDesc, rules: $state.snapshot(roleRules) }));
    if (saved) {
      roleOpen = false;
      await refresh();
    }
  }
  async function deleteRole() {
    if (roleId && (await run(commands.deleteRole(roleId))) !== undefined) {
      roleOpen = false;
      await refresh();
    }
  }

  // ---- personas ----
  type Texts = Record<string, Record<string, string>>;
  const blankTexts = (): Texts => Object.fromEntries(LOCALES.map((l) => [l, Object.fromEntries(LINE_KEYS.map((k) => [k, ""]))]));

  let personaId = $state<string | null>(null);
  let personaCustom = $state(true);
  let personaName = $state("");
  let personaDesc = $state("");
  let texts = $state<Texts>(blankTexts());
  let locale = $state("en");
  let personaOpen = $state(false);

  function newPersona() {
    personaId = null;
    personaCustom = true;
    personaName = "";
    personaDesc = "";
    texts = blankTexts();
    personaOpen = true;
  }
  async function editPersona(id: string, duplicate = false) {
    const p = await run(commands.getPersona(id));
    if (!p) return;
    const t = blankTexts();
    for (const [loc, lines] of Object.entries(p.templates)) {
      t[loc] ??= {};
      for (const [k, v] of Object.entries(lines)) t[loc][k] = variantsToLines(v);
    }
    texts = t;
    personaDesc = p.description;
    personaId = duplicate ? null : p.id;
    personaCustom = duplicate ? true : p.is_custom;
    personaName = duplicate ? `${tr(loc.current, "builders.copy_suffix", { name: p.name })}` : p.name;
    personaOpen = true;
  }
  async function savePersona() {
    const templates: Record<string, Record<string, string[]>> = {};
    for (const [loc, lines] of Object.entries(texts)) {
      const out: Record<string, string[]> = {};
      for (const [k, v] of Object.entries(lines)) {
        const variants = linesToVariants(v);
        if (variants.length) out[k] = variants;
      }
      if (Object.keys(out).length) templates[loc] = out;
    }
    const saved = await run(commands.savePersona(personaId, { name: personaName, description: personaDesc, templates }));
    if (saved) {
      personaOpen = false;
      await refresh();
    }
  }
  async function deletePersona() {
    if (personaId && (await run(commands.deletePersona(personaId))) !== undefined) {
      personaOpen = false;
      await refresh();
    }
  }
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}

<section>
  <h2>{tr(loc.current, "builders.roles")}</h2>
  <ul>
    {#each roles as r (r.id)}
      <li>
        <button onclick={() => editRole(r)}>{r.name}</button>
        {#if !r.is_custom}<small>{tr(loc.current, "builders.builtin_readonly")}</small>{/if}
      </li>
    {/each}
  </ul>
  <button onclick={newRole}>{tr(loc.current, "builders.new_role")}</button>

  {#if roleOpen}
    <fieldset disabled={!roleCustom}>
      <label>{tr(loc.current, "builders.name")} <input bind:value={roleName} /></label>
      <label>{tr(loc.current, "builders.description")} <input bind:value={roleDesc} /></label>
      {#each roleRules as rule, i (i)}
        <div class="row">
          <select value={rule.trigger.type} onchange={(e) => setTriggerType(i, e.currentTarget.value as Trigger["type"])} aria-label={tr(loc.current, "builders.trigger_type")}>
            {#each TRIGGER_TYPES as t (t)}<option value={t}>{t}</option>{/each}
          </select>
          {#if rule.trigger.type === "daily_at"}
            <input type="time" bind:value={rule.trigger.time} aria-label={tr(loc.current, "builders.time")} />
          {:else if rule.trigger.type === "task_due_soon"}
            <input type="number" min="1" bind:value={rule.trigger.minutes_before} aria-label={tr(loc.current, "builders.minutes_before")} />
          {/if}
          <button type="button" onclick={() => roleRules.splice(i, 1)}>{tr(loc.current, "builders.remove")}</button>
        </div>
      {/each}
      <button type="button" onclick={() => roleRules.push({ trigger: { type: "task_start" } })}>{tr(loc.current, "builders.add_rule")}</button>
    </fieldset>
    {#if roleCustom}
      <p>
        <button onclick={saveRole}>{tr(loc.current, "builders.save")}</button>
        {#if roleId}<button onclick={deleteRole}>{tr(loc.current, "builders.delete")}</button>{/if}
      </p>
    {/if}
  {/if}
</section>

<section>
  <h2>{tr(loc.current, "builders.personas")}</h2>
  <ul>
    {#each personas as p (p.id)}
      <li>
        <button onclick={() => editPersona(p.id)}>{p.name}</button>
        <button onclick={() => editPersona(p.id, true)}>{tr(loc.current, "builders.duplicate")}</button>
      </li>
    {/each}
  </ul>
  <button onclick={newPersona}>{tr(loc.current, "builders.new_persona")}</button>

  {#if personaOpen}
    <fieldset disabled={!personaCustom}>
      <label>{tr(loc.current, "builders.name")} <input bind:value={personaName} /></label>
      <label>{tr(loc.current, "builders.description")} <input bind:value={personaDesc} /></label>
      <div class="row">
        {#each LOCALES as l (l)}
          <button type="button" aria-pressed={locale === l} class:active={locale === l} onclick={() => (locale = l)}>{l}</button>
        {/each}
      </div>
      <p class="muted">{tr(loc.current, "builders.variants_hint")}</p>
      {#each LINE_KEYS as k (k)}
        <label>{k} <textarea rows="2" bind:value={texts[locale][k]}></textarea></label>
      {/each}
    </fieldset>
    {#if personaCustom}
      <p>
        <button onclick={savePersona}>{tr(loc.current, "builders.save")}</button>
        {#if personaId}<button onclick={deletePersona}>{tr(loc.current, "builders.delete")}</button>{/if}
      </p>
    {:else}
      <p class="muted">{tr(loc.current, "builders.persona_readonly")}</p>
    {/if}
  {/if}
</section>

<style>
  .row { display: flex; gap: 0.4rem; align-items: center; margin: 0.3rem 0; }
  textarea { display: block; width: 100%; box-sizing: border-box; }
  .active { font-weight: bold; }
  fieldset { margin: 0.5rem 0; }
</style>
