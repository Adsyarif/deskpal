/** Wraps an async task so runs never overlap: calls during a run coalesce into one rerun after it. */
export function serialized(task: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let dirty = false;
  const run = async (): Promise<void> => {
    do {
      dirty = false;
      try {
        await task();
      } catch (e) {
        console.error(e);
      }
    } while (dirty);
    running = null;
  };
  return () => {
    if (running) {
      dirty = true;
      return running;
    }
    return (running = run());
  };
}
