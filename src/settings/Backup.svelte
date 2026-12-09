<script lang="ts">
  import { onMount } from "svelte";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { commands, type BackupHistoryRow } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t } from "../shared/i18n";


  const loc = createLocale();

  let history = $state<BackupHistoryRow[]>([]);
  let error = $state("");
  let info = $state("");
  let busy = $state(false);

  async function refresh() {
    try {
      history = await commands.listBackupHistory();
    } catch (e) {
      error = describeError(e);
    }
  }
  onMount(refresh);

  function defaultName(): string {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    return `deskpal-backup-${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}.zip`;
  }

  async function act(fn: () => Promise<string | null>) {
    busy = true;
    error = "";
    info = "";
    try {
      info = (await fn()) ?? "";
    } catch (e) {
      error = describeError(e);
    } finally {
      busy = false;
      await refresh();
    }
  }

  const doExport = () =>
    act(async () => {
      const path = await save({ defaultPath: defaultName(), filters: [{ name: t(loc.current, "backup.filter_name"), extensions: ["zip"] }] });
      if (!path) return null;
      await commands.exportBackup(path);
      return t(loc.current, "backup.exported");
    });

  const doImport = () =>
    act(async () => {
      const path = await open({ multiple: false, filters: [{ name: t(loc.current, "backup.filter_name"), extensions: ["zip"] }] });
      if (typeof path !== "string") return null;
      if (!(await ask(t(loc.current, "backup.confirm_replace"), { kind: "warning" }))) return null;
      await commands.importBackup(path);
      return t(loc.current, "backup.imported");
    });
</script>

<section>
  <h2>{t(loc.current, "backup.heading")}</h2>
  <p>
    <button disabled={busy} onclick={doExport}>{t(loc.current, "backup.export")}</button>
    <button disabled={busy} onclick={doImport}>{t(loc.current, "backup.import")}</button>
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if info}<p role="status">{info}</p>{/if}

  <table>
    <thead><tr><th>{t(loc.current, "backup.col.when")}</th><th>{t(loc.current, "backup.col.kind")}</th><th>{t(loc.current, "backup.col.file")}</th><th>{t(loc.current, "backup.col.status")}</th><th>{t(loc.current, "backup.col.error")}</th></tr></thead>
    <tbody>
      {#each history as h, i (i)}
        <tr>
          <td>{new Date(h.created_at).toLocaleString(loc.current === "id" ? "id-ID" : "en-US")}</td>
          <td>{h.kind}</td>
          <td>{h.file_name}</td>
          <td>{h.status}</td>
          <td>{h.error ?? ""}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</section>

<style>
  table { border-collapse: collapse; width: 100%; font-size: 0.9em; }
  th, td { text-align: left; padding: 0.25rem 0.5rem; border-bottom: 1px solid var(--border); }
</style>
