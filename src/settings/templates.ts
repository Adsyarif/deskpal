export function linesToVariants(text: string): string[] {
  return text
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0);
}

export function variantsToLines(v: string[]): string {
  return v.join("\n");
}
