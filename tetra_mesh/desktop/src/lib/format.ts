// Display-formatting helpers. The cardinal rule (Section 26.2): never invent a
// value — when the backend reports `null`, render the explicit "Unknown" state.

/** The literal the UI shows when a value is genuinely unknown. */
export const UNKNOWN = "Unknown";

/** Format a byte count with binary units. */
export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) {
    return UNKNOWN;
  }
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const units = ["KiB", "MiB", "GiB", "TiB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[unit]}`;
}

/** Format a byte/second rate. */
export function formatRate(bytesPerSecond: number | null | undefined): string {
  if (bytesPerSecond === null || bytesPerSecond === undefined) {
    return UNKNOWN;
  }
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** Format a millisecond duration compactly. */
export function formatDurationMs(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) {
    return UNKNOWN;
  }
  if (ms < 1000) {
    return `${ms} ms`;
  }
  const seconds = ms / 1000;
  if (seconds < 60) {
    return `${seconds.toFixed(1)} s`;
  }
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return `${minutes}m ${rest}s`;
}

/** Format a speedup ratio, or the unknown literal. */
export function formatSpeedup(speedup: number | null | undefined): string {
  if (speedup === null || speedup === undefined) {
    return UNKNOWN;
  }
  return `${speedup.toFixed(2)}\u00d7`;
}

/** Format a percentage (0-100). */
export function formatPercent(
  pct: number | null | undefined,
  digits = 1,
): string {
  if (pct === null || pct === undefined) {
    return UNKNOWN;
  }
  return `${pct.toFixed(digits)}%`;
}

/** Format an RFC 3339 timestamp as a local time string. */
export function formatClock(rfc3339: string | null | undefined): string {
  if (!rfc3339) {
    return UNKNOWN;
  }
  const d = new Date(rfc3339);
  if (Number.isNaN(d.getTime())) {
    return UNKNOWN;
  }
  return d.toLocaleTimeString();
}

/** Human-readable device role. */
export function formatRole(role: string | null | undefined): string {
  if (!role) {
    return UNKNOWN;
  }
  return role.charAt(0).toUpperCase() + role.slice(1);
}
