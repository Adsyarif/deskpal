<script lang="ts">
  import { onMount } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { commands, events, type Task, type TaskInput_Deserialize } from "../shared/bindings";
  import { describeError } from "../shared/errors";
  import { createLocale } from "../shared/locale.svelte";
  import { t as tr } from "../shared/i18n";

  const loc = createLocale();

  const COLORS = ["#FFE680", "#FFB3C7", "#B8E0FF", "#C5F0B8", "#E3C8FF"];
  const COLOR_NAMES = ["yellow", "pink", "blue", "green", "purple"] as const;
  const CARD_W = 200;

  let tasks = $state<Task[]>([]);
  let showDone = $state(false);
  let error = $state("");
  let title = $state("");
  let deadline = $state("");
  let color = $state(COLORS[0]);
  let now = $state(Date.now());
  let tagFilter = $state("");

  // Live drag position for one card, kept out of `tasks` until the drop is saved.
  let drag = $state<{ id: string; x: number; y: number; offX: number; offY: number } | null>(null);

  const allTags = $derived([...new Set(tasks.flatMap((t) => t.tags))].sort());
  const visible = $derived(
    tasks.filter((t) => (showDone || t.status === "open") && (!tagFilter || t.tags.includes(tagFilter))),
  );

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
    tasks = (await run(commands.listTasks())) ?? tasks;
  }

  function toInput(t: Task, patch: Partial<TaskInput_Deserialize> = {}): TaskInput_Deserialize {
    return {
      title: t.title,
      body: t.body,
      color: t.color,
      tags: t.tags,
      start_at: t.start_at,
      deadline: t.deadline,
      board_x: t.board_x,
      board_y: t.board_y,
      ...patch,
    };
  }

  /** Cards without a saved spot flow into a grid. */
  function pos(t: Task, i: number) {
    if (drag?.id === t.id) return { x: drag.x, y: drag.y };
    if (t.board_x != null && t.board_y != null) return { x: t.board_x, y: t.board_y };
    return { x: 16 + (i % 4) * (CARD_W + 16), y: 16 + Math.floor(i / 4) * 180 };
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    const created = await run(
      commands.createTask({
        title,
        body: "",
        color,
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

  async function saveBody(t: Task, body: string) {
    if (body !== t.body && (await run(commands.updateTask(t.id, toInput(t, { body }))))) await refresh();
  }

  async function saveTags(t: Task, text: string) {
    const tags = text.split(",").map((s) => s.trim()).filter(Boolean);
    if (tags.join(",") !== t.tags.join(",") && (await run(commands.updateTask(t.id, toInput(t, { tags })))))
      await refresh();
  }

  async function exportTasks() {
    const path = await save({
      filters: [
        { name: "CSV", extensions: ["csv"] },
        { name: "Markdown", extensions: ["md"] },
      ],
    });
    if (!path) return;
    const format = path.toLowerCase().endsWith(".md") ? "markdown" : "csv";
    await run(commands.exportTasks(path, format, tagFilter || null));
  }

  async function complete(t: Task) {
    if (await run(commands.completeTask(t.id))) await refresh();
  }

  function startDrag(e: PointerEvent, t: Task, i: number) {
    if ((e.target as HTMLElement).closest("button, textarea, input")) return;
    const p = pos(t, i);
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id: t.id, x: p.x, y: p.y, offX: e.clientX - p.x, offY: e.clientY - p.y };
  }

  function moveDrag(e: PointerEvent) {
    if (drag) {
      drag.x = Math.max(0, e.clientX - drag.offX);
      drag.y = Math.max(0, e.clientY - drag.offY);
    }
  }

  async function endDrag(t: Task) {
    if (!drag || drag.id !== t.id) return;
    const { x, y } = drag;
    drag = null;
    if (x === t.board_x && y === t.board_y) return;
    t.board_x = x; // optimistic, avoids a jump back before refresh
    t.board_y = y;
    await run(commands.updateTask(t.id, toInput(t, { board_x: x, board_y: y })));
    await refresh();
  }

  function dueLabel(t: Task): { text: string; cls: string } | null {
    if (!t.deadline) return null;
    const ms = new Date(t.deadline).getTime() - now;
    const text = new Date(t.deadline).toLocaleString(loc.current === "id" ? "id-ID" : "en-US", { dateStyle: "short", timeStyle: "short" });
    if (t.status === "done") return { text, cls: "" };
    if (ms <= 0) return { text: tr(loc.current, "board.overdue", { when: text }), cls: "overdue" };
    if (ms <= 15 * 60_000) return { text: tr(loc.current, "board.due_soon", { when: text }), cls: "soon" };
    return { text, cls: "" };
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(() => (now = Date.now()), 30_000);
    const unlisten = events.domainEventMsg.listen(({ payload }) => {
      if (payload.type.startsWith("task_") && !drag) void refresh();
    });
    return () => {
      clearInterval(timer);
      void unlisten.then((f) => f());
    };
  });
</script>

<header>
  <form onsubmit={add}>
    <input placeholder={tr(loc.current, "board.new_note")} bind:value={title} maxlength="200" required aria-label={tr(loc.current, "board.title")} />
    <input type="datetime-local" bind:value={deadline} aria-label={tr(loc.current, "board.deadline")} />
    <div class="swatches" role="radiogroup" aria-label={tr(loc.current, "board.color")}>
      {#each COLORS as c, ci (c)}
        <button type="button" class="swatch" class:sel={c === color} style:background={c} aria-label={tr(loc.current, `board.color.${COLOR_NAMES[ci]}`)} aria-checked={c === color} role="radio" onclick={() => (color = c)}></button>
      {/each}
    </div>
    <button type="submit">{tr(loc.current, "board.add")}</button>
  </form>
  <div class="tools">
    <select bind:value={tagFilter} aria-label={tr(loc.current, "board.filter_tag")}>
      <option value="">{tr(loc.current, "board.all_tags")}</option>
      {#each allTags as tag (tag)}<option value={tag}>{tag}</option>{/each}
    </select>
    <button type="button" onclick={exportTasks}>{tr(loc.current, "board.export")}</button>
    <label><input type="checkbox" bind:checked={showDone} /> {tr(loc.current, "board.show_done")}</label>
  </div>
</header>
{#if error}<p class="error" role="alert">{error}</p>{/if}

<main>
  {#each visible as t, i (t.id)}
    {@const p = pos(t, i)}
    {@const due = dueLabel(t)}
    <article
      class="card"
      class:done={t.status === "done"}
      class:lifted={drag?.id === t.id}
      style:background={t.color}
      style:transform={`translate(${p.x}px, ${p.y}px)`}
      onpointerdown={(e) => startDrag(e, t, i)}
      onpointermove={moveDrag}
      onpointerup={() => endDrag(t)}
    >
      <h3>{t.title}</h3>
      <textarea placeholder={tr(loc.current, "board.notes")} value={t.body} maxlength="5000" onchange={(e) => saveBody(t, e.currentTarget.value)} aria-label={tr(loc.current, "board.notes")}></textarea>
      <input class="tags" placeholder={tr(loc.current, "board.tags_placeholder")} value={t.tags.join(", ")} maxlength="400" onchange={(e) => saveTags(t, e.currentTarget.value)} aria-label={tr(loc.current, "board.tags")} />
      <footer>
        {#if due}<span class={due.cls}>{due.text}</span>{:else}<span></span>{/if}
        {#if t.status === "open"}<button onclick={() => complete(t)} aria-label={tr(loc.current, "board.mark_done")}>✓</button>{/if}
      </footer>
    </article>
  {:else}
    <p class="empty">{tr(loc.current, "board.empty")}</p>
  {/each}
</main>

<style>
  header { display: flex; gap: 12px; align-items: center; justify-content: space-between; padding: 10px 16px; background: var(--surface); border-bottom: 1px solid var(--border); position: sticky; top: 0; z-index: 10; }
  form { display: flex; gap: 8px; align-items: center; }
  form input:first-child { width: 240px; }
  .swatches { display: flex; gap: 4px; }
  .swatch { width: 22px; height: 22px; border-radius: 50%; border: 2px solid transparent; padding: 0; cursor: pointer; }
  .swatch.sel { border-color: var(--text); }
  main { position: relative; min-height: calc(100vh - 60px); }
  .card { position: absolute; left: 0; top: 0; width: 200px; min-height: 150px; padding: 10px; box-sizing: border-box; box-shadow: var(--shadow); border-radius: var(--radius); color: #1f2328; cursor: grab; touch-action: none; display: flex; flex-direction: column; }
  .card.lifted { cursor: grabbing; box-shadow: var(--shadow-lg); z-index: 5; }
  .card.done { opacity: 0.55; }
  .card.done h3 { text-decoration: line-through; }
  h3 { margin: 0 0 6px; font-size: 15px; word-break: break-word; }
  textarea { flex: 1; min-height: 60px; background: transparent; border: none; color: inherit; resize: none; font: inherit; font-size: 13px; }
  .tools { display: flex; gap: 8px; align-items: center; }
  .tags { font-size: 12px; background: rgba(255,255,255,.5); border: none; color: inherit; min-height: 0; padding: 2px 4px; margin-bottom: 4px; }
  footer { display: flex; justify-content: space-between; align-items: center; font-size: 12px; }
  .overdue { color: #8c1d18; font-weight: 600; }
  .soon { color: #7a4500; font-weight: 600; }
  .error { color: var(--danger); margin: 8px 16px; }
  .empty { padding: var(--space-6); color: var(--text-muted); }
</style>
