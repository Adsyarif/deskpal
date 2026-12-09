<script lang="ts">
  import { onMount } from "svelte";
  import { commands, type HotkeysView_Serialize } from "../shared/bindings";
  import { describeError, isIpcError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t } from "../shared/i18n";

  const loc = createLocale();

  const LABELS = {
    toggle_overlays: "hotkeys.toggle_overlays",
    open_board: "hotkeys.open_board",
    snooze_30: "hotkeys.snooze_30",
  } as const;

  let view = $state<HotkeysView_Serialize | null>(null);
  let draft = $state<Record<string, string>>({});
  let fieldErrors = $state<Record<string, string>>({});
  let error = $state("");
  let info = $state("");
  let busy = $state(false);

  function load(v: HotkeysView_Serialize) {
    view = v;
    draft = { ...v.bindings };
  }

  onMount(async () => {
    try {
      load(await commands.getHotkeys());
    } catch (e) {
      error = describeError(e);
    }
  });

  async function save() {
    busy = true;
    error = "";
    info = "";
    fieldErrors = {};
    try {
      load(await commands.setHotkeys(draft));
      info = t(loc.current, "hotkeys.saved");
    } catch (e) {
      if (isIpcError(e) && e.field && e.field in LABELS) fieldErrors = { [e.field]: e.message };
      else error = describeError(e);
    } finally {
      busy = false;
    }
  }
</script>

<section>
  <h2>{t(loc.current, "hotkeys.heading")}</h2>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if view}
    <table>
      <tbody>
        {#each (Object.keys(LABELS) as (keyof typeof LABELS)[]) as action (action)}
          {@const s = view.status[action]}
          <tr>
            <td><label for="hk-{action}">{t(loc.current, LABELS[action])}</label></td>
            <td>
              <input id="hk-{action}" bind:value={draft[action]} aria-invalid={!!fieldErrors[action]} aria-describedby={fieldErrors[action] ? `hk-${action}-err` : undefined} />
              {#if fieldErrors[action]}<div id="hk-{action}-err" class="error" role="alert">{fieldErrors[action]}</div>{/if}
            </td>
            <td>
              {#if s?.kind === "registered"}<span class="chip ok">{t(loc.current, "hotkeys.registered")}</span>
              {:else if s?.kind === "conflict"}<span class="chip warn">{t(loc.current, "hotkeys.conflict")}</span>
              {:else if s?.kind === "invalid"}<span class="chip bad" title={s.message}>{t(loc.current, "hotkeys.invalid")}</span>{/if}
            </td>
            <td>
              {#if s?.kind === "conflict" && s.suggested_fallback}
                {@const fb = s.suggested_fallback}
                <button onclick={() => (draft[action] = fb)}>{t(loc.current, "hotkeys.use", { key: fb })}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button onclick={save} disabled={busy}>{t(loc.current, "hotkeys.save")}</button>
    {#if info}<span class="muted">{info}</span>{/if}
  {/if}
</section>

<style>
  td { padding: 0.25rem 0.5rem 0.25rem 0; vertical-align: top; }
  .chip { color: var(--chip-text); padding: 0.1rem 0.4rem; border-radius: 999px; font-size: 0.85em; }
  .ok { background: var(--chip-ok); }
  .warn { background: var(--chip-warn); }
  .bad { background: var(--chip-bad); }
  .error { color: var(--danger); }
  .muted { color: var(--text-muted); margin-left: 0.5rem; }
</style>
