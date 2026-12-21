import { useEffect, useMemo, useRef } from 'react';
import type { AssetType, IndexResult } from '../../../shared/types';
import { useI18n } from '../i18n';

interface Props {
  index: IndexResult;
  filteredCount: number;
  onClose(): void;
}

const TYPES: Array<{ type: AssetType; labelKey: string }> = [
  { type: 'texture', labelKey: 'filter.texture' },
  { type: 'audio', labelKey: 'filter.audio' },
  { type: 'video', labelKey: 'filter.video' },
  { type: 'data', labelKey: 'filter.data' },
  { type: 'font', labelKey: 'filter.font' },
  { type: 'archive', labelKey: 'filter.archive' },
  { type: 'other', labelKey: 'filter.other' }
];

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export default function StatsDialog({ index, filteredCount, onClose }: Props) {
  const { t } = useI18n();
  const closeRef = useRef<HTMLButtonElement>(null);
  const stats = useMemo(() => {
    const byType = new Map<AssetType, { count: number; size: number }>();
    for (const { type } of TYPES) byType.set(type, { count: 0, size: 0 });
    let encrypted = 0;
    let totalSize = 0;
    for (const asset of index.assets) {
      const current = byType.get(asset.type) ?? { count: 0, size: 0 };
      current.count += 1;
      current.size += asset.size;
      byType.set(asset.type, current);
      if (asset.encrypted) encrypted += 1;
      totalSize += asset.size;
    }
    return { byType, encrypted, totalSize };
  }, [index]);

  useEffect(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      previousFocus?.focus();
    };
  }, [onClose]);

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        className="modal stats-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={t('stats.title')}
        onClick={(event) => event.stopPropagation()}
      >
        <h3>{t('stats.title')}</h3>
        <div className="stats-source">
          <strong>{index.engine.toUpperCase()}</strong>
          <span title={index.root}>{index.root}</span>
        </div>
        <div className="stats-summary">
          <span>{t('stats.total', { n: index.assets.length })}</span>
          <span>{t('stats.totalSize', { size: formatSize(stats.totalSize) })}</span>
          <span>{t('stats.filtered', { n: filteredCount })}</span>
          <span>{t('stats.encrypted', { n: stats.encrypted })}</span>
          <span>{t('stats.plain', { n: index.assets.length - stats.encrypted })}</span>
        </div>
        <table className="stats-table">
          <thead>
            <tr>
              <th>{t('stats.type')}</th>
              <th>{t('stats.count')}</th>
              <th>{t('stats.size')}</th>
            </tr>
          </thead>
          <tbody>
            {TYPES.map(({ type, labelKey }) => {
              const value = stats.byType.get(type)!;
              return (
                <tr key={type}>
                  <td>{t(labelKey)}</td>
                  <td>{value.count}</td>
                  <td>{formatSize(value.size)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <div className="modal-actions">
          <button ref={closeRef} type="button" className="btn-primary" onClick={onClose}>
            {t('about.ok')}
          </button>
        </div>
      </div>
    </div>
  );
}
