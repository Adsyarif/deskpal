<script lang="ts">
  import { onMount } from "svelte";
  import { commands, type HotkeysView_Serialize } from "../shared/bindings";
  import { describeError, isIpcError } from "../shared/errors";

  const LABELS: Record<string, string> = {
    toggle_overlays: "Show / hide characters",
    open_board: "Open board",
    snooze_30: "Snooze 30 minutes",
  };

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
      info = "Saved.";
    } catch (e) {
      if (isIpcError(e) && e.field && e.field in LABELS) fieldErrors = { [e.field]: e.message };
      else error = describeError(e);
    } finally {
      busy = false;
    }
  }
</script>

<section>
  <h2>Hotkeys</h2>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if view}
    <table>
      <tbody>
        {#each Object.keys(LABELS) as action (action)}
          {@const s = view.status[action]}
          <tr>
            <td><label for="hk-{action}">{LABELS[action]}</label></td>
            <td>
              <input id="hk-{action}" bind:value={draft[action]} aria-invalid={!!fieldErrors[action]} />
              {#if fieldErrors[action]}<div class="error" role="alert">{fieldErrors[action]}</div>{/if}
            </td>
            <td>
              {#if s?.kind === "registered"}<span class="chip ok">Registered</span>
              {:else if s?.kind === "conflict"}<span class="chip warn">Conflict</span>
              {:else if s?.kind === "invalid"}<span class="chip bad" title={s.message}>Invalid</span>{/if}
            </td>
            <td>
              {#if s?.kind === "conflict" && s.suggested_fallback}
                {@const fb = s.suggested_fallback}
                <button onclick={() => (draft[action] = fb)}>Use {fb}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button onclick={save} disabled={busy}>Save</button>
    {#if info}<span class="muted">{info}</span>{/if}
  {/if}
</section>

<style>
  td { padding: 0.25rem 0.5rem 0.25rem 0; vertical-align: top; }
  .chip { padding: 0.1rem 0.4rem; border-radius: 999px; font-size: 0.85em; }
  .ok { background: #d8f0dc; }
  .warn { background: #fde7b0; }
  .bad { background: #f6c9cf; }
  .error { color: #b00020; }
  .muted { color: #666; margin-left: 0.5rem; }
</style>
