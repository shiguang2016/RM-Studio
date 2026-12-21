export type RecentKind = 'directory' | 'archive';

export interface RecentEntry {
  path: string;
  kind: RecentKind;
  openedAt: number;
}

const STORAGE_KEY = 'rm-studio-recent';
export const MAX_RECENT_ENTRIES = 10;

function isRecentEntry(value: unknown): value is RecentEntry {
  if (!value || typeof value !== 'object') return false;
  const entry = value as Partial<RecentEntry>;
  return (
    typeof entry.path === 'string' &&
    entry.path.trim().length > 0 &&
    (entry.kind === 'directory' || entry.kind === 'archive') &&
    typeof entry.openedAt === 'number' &&
    Number.isFinite(entry.openedAt)
  );
}

function pathKey(path: string): string {
  return path.trim().replace(/\//g, '\\').toLowerCase();
}

export function addRecentEntry(
  entries: readonly RecentEntry[],
  path: string,
  kind: RecentKind,
  openedAt = Date.now()
): RecentEntry[] {
  const normalizedPath = path.trim();
  if (!normalizedPath) return [...entries];
  const key = pathKey(normalizedPath);
  return [
    { path: normalizedPath, kind, openedAt },
    ...entries.filter((entry) => pathKey(entry.path) !== key)
  ].slice(0, MAX_RECENT_ENTRIES);
}

export function loadRecentEntries(): RecentEntry[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]');
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isRecentEntry).slice(0, MAX_RECENT_ENTRIES);
  } catch {
    return [];
  }
}

export function saveRecentEntries(entries: readonly RecentEntry[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(entries.slice(0, MAX_RECENT_ENTRIES)));
  } catch {
    /* 最近记录保存失败不影响打开游戏。 */
  }
}

export function clearStoredRecentEntries(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    /* 清空界面状态仍然有效。 */
  }
}
