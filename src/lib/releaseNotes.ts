/** Turns GitHub release Markdown into compact plain text for the update card. */
export function formatReleaseNotes(markdown: string | null | undefined): string {
  if (!markdown) return "";
  const out: string[] = [];
  for (const raw of markdown.replace(/\r\n?/g, "\n").split("\n")) {
    if (!raw.trim()) {
      out.push("");
      continue;
    }
    if (/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(raw)) continue;
    out.push(
      raw
        .trim()
        .replace(/^#{1,6}\s+/, "")
        .replace(/^[-*]\s+/, "• ")
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\[([^\]]+)\]\(([^)]+)\)/g, "$1")
        .replace(/\*\*([^*]+)\*\*/g, "$1")
        .replace(/__([^_]+)__/g, "$1")
        .replace(/`([^`]+)`/g, "$1"),
    );
  }
  while (out.length && !out[0]) out.shift();
  // Drop a leading title line that only repeats the app and version.
  if (out[0] && /^(?:wallpaper studio\s+)?v?\d+(?:\.\d+){1,2}$/i.test(out[0])) out.shift();
  return out.join("\n").replace(/\n{3,}/g, "\n\n").trim();
}
