<script lang="ts">
  import { onMount } from "svelte";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { commands, type BackupHistoryRow } from "../shared/bindings";
  import { describeError } from "../shared/errors";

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
      const path = await save({ defaultPath: defaultName(), filters: [{ name: "DeskPal backup", extensions: ["zip"] }] });
      if (!path) return null;
      await commands.exportBackup(path);
      return "Backup exported.";
    });

  const doImport = () =>
    act(async () => {
      const path = await open({ multiple: false, filters: [{ name: "DeskPal backup", extensions: ["zip"] }] });
      if (typeof path !== "string") return null;
      if (!(await ask("This replaces all current data. Continue?", { kind: "warning" }))) return null;
      await commands.importBackup(path);
      return "Backup imported.";
    });
</script>

<section>
  <h2>Backup</h2>
  <p>
    <button disabled={busy} onclick={doExport}>Export backup</button>
    <button disabled={busy} onclick={doImport}>Import backup</button>
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if info}<p role="status">{info}</p>{/if}

  <table>
    <thead><tr><th>When</th><th>Kind</th><th>File</th><th>Status</th><th>Error</th></tr></thead>
    <tbody>
      {#each history as h, i (i)}
        <tr>
          <td>{new Date(h.created_at).toLocaleString()}</td>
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
  th, td { text-align: left; padding: 0.25rem 0.5rem; border-bottom: 1px solid #ddd; }
</style>
