export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = n / 1024;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i += 1;
  }
  return `${Number(value.toFixed(1))} ${units[i]}`;
}

export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

const isPositiveDimension = (n: number | null | undefined): n is number =>
  typeof n === "number" && Number.isFinite(n) && n > 0;

export function formatResolution(
  width: number | null | undefined,
  height: number | null | undefined,
): string {
  if (!isPositiveDimension(width) || !isPositiveDimension(height)) return "—";
  return `${width} × ${height}`;
}

const ASPECT_RATIOS: Array<[number, string]> = [
  [16 / 9, "16:9"],
  [16 / 10, "16:10"],
  [4 / 3, "4:3"],
  [3 / 2, "3:2"],
  [64 / 27, "21:9"],
  [21 / 9, "21:9"],
  [9 / 16, "9:16"],
  [10 / 16, "10:16"],
  [3 / 4, "3:4"],
  [2 / 3, "2:3"],
  [1, "1:1"],
];

export function formatAspectRatio(
  width: number | null | undefined,
  height: number | null | undefined,
): string {
  if (!isPositiveDimension(width) || !isPositiveDimension(height)) return "—";
  const ratio = width / height;
  for (const [target, label] of ASPECT_RATIOS) {
    if (Math.abs(ratio - target) / target < 0.015) return label;
  }
  const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));
  const divisor = gcd(width, height);
  const w = width / divisor;
  const h = height / divisor;
  if (w <= 40 && h <= 40) return `${w}:${h}`;
  return `${ratio.toFixed(2)}:1`;
}
