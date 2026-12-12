import { useEffect, useMemo, useRef, useState } from 'react';
import type { AssetEntry } from '../../../shared/types';
import { useI18n } from '../i18n';

interface Props {
  assets: AssetEntry[];
  /** 预览选中（单选） */
  selectedId: string | null;
  /** 操作选择集（多选） */
  selectedIds: ReadonlySet<string>;
  onRowClick(asset: AssetEntry, ids: ReadonlySet<string>): void;
  onRowContextMenu(asset: AssetEntry, ids: ReadonlySet<string>, x: number, y: number): void;
}

type SortKey = 'name' | 'container' | 'type' | 'size';
interface SortState {
  key: SortKey;
  asc: boolean;
}

/** 固定行高（px），必须与 styles.css 里 .asset-list td 的高度一致 */
const ROW_HEIGHT = 22;
/** 可视区上下各多渲染几行，减少快速滚动时的白屏 */
const OVERSCAN = 8;
/** 行数超过该阈值才启用虚拟滚动；小列表直接全渲染，行为最简单 */
const VIRTUAL_THRESHOLD = 1000;

/**
 * 左侧资产列表（对应 AssetStudio 的 Asset List）。
 * 支持：点击单选预览 / Ctrl 多选 / Shift 范围多选 / 右键菜单 / 表头排序。
 * 大列表（>1000 行）启用固定行高虚拟滚动，只渲染可视区 ±OVERSCAN 行，避免 DOM 爆炸。
 */
export default function AssetList({ assets, selectedId, selectedIds, onRowClick, onRowContextMenu }: Props) {
  const { t } = useI18n();
  const [sort, setSort] = useState<SortState>({ key: 'name', asc: true });
  /** Shift 范围选择的锚点（在 sorted 中的下标） */
  const anchorRef = useRef<number>(-1);

  const [scrollTop, setScrollTop] = useState(0);
  const [viewportH, setViewportH] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);

  // 视口高度：首次挂载读一次，随后用 ResizeObserver 跟踪窗口/分栏尺寸变化
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    setViewportH(el.clientHeight);
    const ro = new ResizeObserver(() => setViewportH(el.clientHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const sorted = useMemo(() => {
    const copy = [...assets];
    copy.sort((a, b) => {
      const av = a[sort.key];
      const bv = b[sort.key];
      const cmp =
        typeof av === 'number' && typeof bv === 'number'
          ? av - bv
          : String(av).localeCompare(String(bv));
      return sort.asc ? cmp : -cmp;
    });
    return copy;
  }, [assets, sort]);

  // 筛选/排序变化后回到顶部，避免停留在一个已不存在的滚动位置
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
    setScrollTop(0);
    anchorRef.current = -1;
  }, [assets, sort]);

  const virtual = sorted.length > VIRTUAL_THRESHOLD;

  /** 可见行的真实下标区间 [start, end) */
  const { start, end } = useMemo(() => {
    if (!virtual) return { start: 0, end: sorted.length };
    const s = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
    const visibleCount = Math.ceil((viewportH || 600) / ROW_HEIGHT);
    const e = Math.min(sorted.length, s + visibleCount + OVERSCAN * 2);
    return { start: s, end: e };
  }, [virtual, scrollTop, viewportH, sorted.length]);

  /** 统一的选择计算：返回新的选择集 */
  const computeSelection = (index: number, e: React.MouseEvent): Set<string> => {
    const asset = sorted[index];
    if (e.shiftKey && anchorRef.current >= 0) {
      const [lo, hi] = [Math.min(anchorRef.current, index), Math.max(anchorRef.current, index)];
      const next = new Set(selectedIds);
      for (let i = lo; i <= hi; i++) next.add(sorted[i].id);
      return next;
    }
    if (e.ctrlKey || e.metaKey) {
      const next = new Set(selectedIds);
      if (next.has(asset.id)) next.delete(asset.id);
      else next.add(asset.id);
      anchorRef.current = index;
      return next;
    }
    anchorRef.current = index;
    return new Set([asset.id]);
  };

  const handleClick = (index: number, e: React.MouseEvent) => {
    onRowClick(sorted[index], computeSelection(index, e));
  };

  const handleContextMenu = (index: number, e: React.MouseEvent) => {
    e.preventDefault();
    const asset = sorted[index];
    // 右键落在未选中行上 → 先把它变为单选（AssetStudio 同款行为）
    const ids = selectedIds.has(asset.id) ? new Set(selectedIds) : new Set([asset.id]);
    onRowContextMenu(asset, ids, e.clientX, e.clientY);
  };

  const header = (key: SortKey, label: string) => (
    <th onClick={() => setSort((s) => ({ key, asc: s.key === key ? !s.asc : true }))}>
      {label}
      {sort.key === key ? (sort.asc ? ' ▲' : ' ▼') : ''}
    </th>
  );

  /** index 是 sorted 中的真实下标（虚拟滚动时 = start + i） */
  const renderRow = (a: AssetEntry, index: number) => (
    <tr
      key={a.id}
      className={
        a.id === selectedId ? 'row selected' : selectedIds.has(a.id) ? 'row in-selection' : 'row'
      }
      style={virtual ? { height: ROW_HEIGHT } : undefined}
      onClick={(e) => handleClick(index, e)}
      onContextMenu={(e) => handleContextMenu(index, e)}
    >
      <td title={a.name}>
        {a.encrypted ? '🔒 ' : ''}{a.name}
      </td>
      <td title={a.container}>{a.container}</td>
      <td>{a.type}</td>
      <td className="num">{formatSize(a.size)}</td>
    </tr>
  );

  const visibleRows: AssetEntry[] = [];
  for (let i = start; i < end; i++) visibleRows.push(sorted[i]);

  return (
    <div
      className="asset-list"
      ref={scrollRef}
      onScroll={virtual ? (e) => setScrollTop(e.currentTarget.scrollTop) : undefined}
    >
      <table>
        <thead>
          <tr>
            {header('name', t('list.name'))}
            {header('container', t('list.container'))}
            {header('type', t('list.type'))}
            {header('size', t('list.size'))}
          </tr>
        </thead>
        <tbody>
          {virtual && start > 0 && (
            <tr className="spacer-row" aria-hidden="true">
              <td colSpan={4} style={{ height: start * ROW_HEIGHT, padding: 0, border: 'none' }} />
            </tr>
          )}
          {visibleRows.map((a, i) => renderRow(a, start + i))}
          {virtual && end < sorted.length && (
            <tr className="spacer-row" aria-hidden="true">
              <td
                colSpan={4}
                style={{ height: (sorted.length - end) * ROW_HEIGHT, padding: 0, border: 'none' }}
              />
            </tr>
          )}
        </tbody>
      </table>
      {assets.length === 0 && <div className="empty-hint">{t('list.empty')}</div>}
    </div>
  );
}

function formatSize(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}
