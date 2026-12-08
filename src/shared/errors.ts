import type { IpcError } from "./bindings";

export function isIpcError(e: unknown): e is IpcError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

/** Human-readable message for anything a command can throw or return as an error. */
export function describeError(e: unknown): string {
  if (isIpcError(e)) return e.field ? `${e.field}: ${e.message}` : e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}
