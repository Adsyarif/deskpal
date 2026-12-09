<script lang="ts">
  import { onMount } from "svelte";
  import { ask, open } from "@tauri-apps/plugin-dialog";
  import { commands, events, type CharacterInstance, type PackInfo } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t } from "../shared/i18n";

  const loc = createLocale();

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
      const path = await open({ multiple: false, filters: [{ name: t(loc.current, "packs.filter_name"), extensions: ["zip"] }] });
      if (typeof path !== "string") return null;
      const r = await commands.importPack(path);
      warnings = r.warnings;
      return t(loc.current, "packs.installed", { name: r.pack.name });
    });

  const doDelete = (p: PackInfo) =>
    act(async () => {
      if (!(await ask(t(loc.current, "packs.confirm_delete", { name: p.name }), { kind: "warning" }))) return null;
      await commands.deletePack(p.id);
      return t(loc.current, "packs.deleted");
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
    act(async () => ((await commands.playTestSound(c.id)) ? null : t(loc.current, "packs.no_sound")));

  const addCharacter = () =>
    act(async () => {
      await commands.createCharacter("pal_classic");
      return t(loc.current, "packs.character_added");
    });
</script>

<section>
  <h2>{t(loc.current, "packs.heading")}</h2>
  <p><button disabled={busy} onclick={doImport}>{t(loc.current, "packs.import")}</button></p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if info}<p role="status">{info}</p>{/if}
  {#if warnings.length}
    <ul class="warnings">
      {#each warnings as w, i (i)}<li>{w}</li>{/each}
    </ul>
  {/if}

  <table>
    <thead><tr><th>{t(loc.current, "packs.col.name")}</th><th>{t(loc.current, "packs.col.id")}</th><th>{t(loc.current, "packs.col.voice")}</th><th></th></tr></thead>
    <tbody>
      {#each packs as p (p.id)}
        <tr>
          <td>{p.name}{p.builtin ? t(loc.current, "packs.builtin") : ""}</td>
          <td>{p.id}</td>
          <td>{t(loc.current, p.has_voice ? "packs.yes" : "packs.no")}</td>
          <td>
            {#if !p.builtin}<button disabled={busy} onclick={() => doDelete(p)}>{t(loc.current, "packs.delete")}</button>{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  <h2>{t(loc.current, "packs.characters")}</h2>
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
              <option value={c.pack_id}>{t(loc.current, "packs.missing", { id: c.pack_id })}</option>
            {/if}
          </select>
        </label>
        <label>
          {t(loc.current, "packs.volume")}
          <input type="range" min="0" max="1" step="0.05" disabled={busy} value={c.volume} onchange={(e) => setVolume(c, Number(e.currentTarget.value))} />
        </label>
        <button disabled={busy} onclick={() => testSound(c)}>{t(loc.current, "packs.test_sound")}</button>
      </li>
    {/each}
  </ul>
  <p><button disabled={busy} onclick={addCharacter}>{t(loc.current, "packs.add_character")}</button></p>
</section>

<style>
  table { border-collapse: collapse; width: 100%; font-size: 0.9em; }
  th, td { text-align: left; padding: 0.25rem 0.5rem; border-bottom: 1px solid var(--border); }
  .warnings { color: var(--warning); }
</style>
