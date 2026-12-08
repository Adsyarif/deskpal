<script lang="ts">
  import { onMount } from "svelte";
  import { ask, open } from "@tauri-apps/plugin-dialog";
  import { commands, events, type CharacterInstance, type PackInfo } from "../shared/bindings";
  import { describeError } from "../shared/errors";

  let packs = $state<PackInfo[]>([]);
  let chars = $state<CharacterInstance[]>([]);
  let error = $state("");
  let info = $state("");
  let warnings = $state<string[]>([]);
  let busy = $state(false);

  async function refresh() {
    try {
      [packs, chars] = await Promise.all([commands.listPacks(), commands.getCharacterInstances()]);
    } catch (e) {
      error = describeError(e);
    }
  }

  onMount(() => {
    refresh();
    const unlisten = events.domainEventMsg.listen(({ payload }) => {
      if (payload.type === "pack_changed" || payload.type === "character_updated") refresh();
    });
    return () => void unlisten.then((f) => f());
  });

  async function act(fn: () => Promise<string | null>) {
    busy = true;
    error = "";
    info = "";
    warnings = [];
    try {
      info = (await fn()) ?? "";
    } catch (e) {
      error = describeError(e);
    } finally {
      busy = false;
      await refresh();
    }
  }

  const doImport = () =>
    act(async () => {
      const path = await open({ multiple: false, filters: [{ name: "Character pack", extensions: ["zip"] }] });
      if (typeof path !== "string") return null;
      const r = await commands.importPack(path);
      warnings = r.warnings;
      return `Installed "${r.pack.name}".`;
    });

  const doDelete = (p: PackInfo) =>
    act(async () => {
      if (!(await ask(`Delete pack "${p.name}"?`, { kind: "warning" }))) return null;
      await commands.deletePack(p.id);
      return "Pack deleted.";
    });

  const setPack = (c: CharacterInstance, select: HTMLSelectElement) =>
    act(async () => {
      const packId = select.value;
      select.value = c.pack_id; // show the stored pack until the refresh confirms the change
      await commands.updateCharacter(c.id, {
        pack_id: packId,
        display_name: c.display_name,
        persona_id: c.persona_id,
        volume: c.volume,
        role_ids: c.role_ids,
      });
      return null;
    });

  const setVolume = (c: CharacterInstance, v: number) =>
    act(async () => {
      await commands.updateCharacter(c.id, {
        pack_id: c.pack_id,
        display_name: c.display_name,
        persona_id: c.persona_id,
        volume: v,
        role_ids: c.role_ids,
      });
      return null;
    });

  const testSound = (c: CharacterInstance) =>
    act(async () => ((await commands.playTestSound(c.id)) ? null : "No sound (muted or no device)"));

  const addCharacter = () =>
    act(async () => {
      await commands.createCharacter("pal_classic");
      return "Character added.";
    });
</script>

<section>
  <h2>Character packs</h2>
  <p><button disabled={busy} onclick={doImport}>Import…</button></p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if info}<p role="status">{info}</p>{/if}
  {#if warnings.length}
    <ul class="warnings">
      {#each warnings as w, i (i)}<li>{w}</li>{/each}
    </ul>
  {/if}

  <table>
    <thead><tr><th>Name</th><th>Id</th><th>Voice</th><th></th></tr></thead>
    <tbody>
      {#each packs as p (p.id)}
        <tr>
          <td>{p.name}{p.builtin ? " (built-in)" : ""}</td>
          <td>{p.id}</td>
          <td>{p.has_voice ? "yes" : "no"}</td>
          <td>
            {#if !p.builtin}<button disabled={busy} onclick={() => doDelete(p)}>Delete</button>{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  <h2>Characters</h2>
  <ul>
    {#each chars as c (c.id)}
      <li>
        <label>
          {c.display_name}
          <select
            disabled={busy}
            value={c.pack_id}
            onchange={(e) => setPack(c, e.currentTarget)}
          >
            {#each packs as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
            {#if !packs.some((p) => p.id === c.pack_id)}
              <option value={c.pack_id}>{c.pack_id} (missing)</option>
            {/if}
          </select>
        </label>
        <label>
          Volume
          <input type="range" min="0" max="1" step="0.05" disabled={busy} value={c.volume} onchange={(e) => setVolume(c, Number(e.currentTarget.value))} />
        </label>
        <button disabled={busy} onclick={() => testSound(c)}>Test sound</button>
      </li>
    {/each}
  </ul>
  <p><button disabled={busy} onclick={addCharacter}>Add character</button></p>
</section>

<style>
  table { border-collapse: collapse; width: 100%; font-size: 0.9em; }
  th, td { text-align: left; padding: 0.25rem 0.5rem; border-bottom: 1px solid #ddd; }
  .warnings { color: #8a5a00; }
</style>
