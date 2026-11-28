// Presentation helpers (pure, tested).

/** OneNote shows "Wednesday, November 26, 2026   3:41 PM" under the title. */
export function formatPageDate(ms: number, locale?: string): { date: string; time: string } {
  const d = new Date(ms);
  return {
    date: d.toLocaleDateString(locale, { weekday: "long", year: "numeric", month: "long", day: "numeric" }),
    time: d.toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" }),
  };
}

/** Left indent (px) for page/subpage rows. Clamped: hostile levels can't break layout. */
export function pageIndent(level: number): number {
  const l = Number.isFinite(level) ? Math.min(Math.max(Math.trunc(level), 0), 2) : 0;
  return 12 + l * 16;
}

/** Only `#RRGGBB` is ever put into a style (defence in depth; backend validates too). */
export function safeColor(c: string, fallback = "#7B68EE"): string {
  return /^#[0-9a-fA-F]{6}$/.test(c) ? c : fallback;
}
