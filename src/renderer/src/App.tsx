import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { AssetEntry, AssetType, EncryptionFilter, IndexResult, MvmzHeaderConfig } from '../../shared/types';
import { assertRm, rm } from './api';
import { formatError, formatWarning } from './backend-message';
import FilterBar from './components/FilterBar';
import AssetList from './components/AssetList';
import AssetTree from './components/AssetTree';
import PreviewPanel from './components/PreviewPanel';
import ContextMenu, { type MenuItem } from './components/ContextMenu';
import KeyPanel from './components/KeyPanel';
import AboutDialog from './components/AboutDialog';
import MainMenuBar from './components/MainMenuBar';
import StatsDialog from './components/StatsDialog';
import { useI18n } from './i18n';
import {
  addRecentEntry,
  clearStoredRecentEntries,
  loadRecentEntries,
  saveRecentEntries,
  type RecentEntry
} from './recent';

interface MenuState {
  x: number;
  y: number;
  asset: AssetEntry;
}

interface ExportingState {
  done: number;
  total: number;
  cancelling?: boolean;
}

/**
 * 顶层布局（对照 AssetStudio 截图）：
 * ┌───────────────────────────────────────────────┐
 * │ MainMenuBar（文件/选项/工具/导出/过滤类型/帮助） │
 * ├───────────────────────────────────────────────┤
 * │ Tabs: [Asset List] [Asset Classes]              │
 * ├───────────────────────────────────────────────┤
 * │ Filter: [类型下拉] [名称模糊搜索____________]   │
 * ├──────────────────────────┬────────────────────┤
 * │ AssetList / AssetTree     │ PreviewPanel        │
 * ├──────────────────────────┴────────────────────┤
 * │ StatusBar（资产数 / 选中 / 导出进度 / 警告）    │
 * └───────────────────────────────────────────────┘
 */
export default function App() {
  const { t } = useI18n();
  const [index, setIndex] = useState<IndexResult | null>(null);
  const [tab, setTab] = useState<'list' | 'classes'>('list');
  const [filterText, setFilterText] = useState('');
  const [filterType, setFilterType] = useState<AssetType | 'all'>('all');
  const [encryptionFilter, setEncryptionFilter] = useState<EncryptionFilter>('all');
  const [currentSource, setCurrentSource] = useState<RecentEntry | null>(null);
  const [recentEntries, setRecentEntries] = useState<RecentEntry[]>(loadRecentEntries);
  /** 预览选中（单选） */
  const [selected, setSelected] = useState<AssetEntry | null>(null);
  /** 操作选择集（多选） */
  const [selectedIds, setSelectedIds] = useState<ReadonlySet<string>>(new Set());
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [exporting, setExporting] = useState<ExportingState | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** 手动密钥（null = 跟随自动检测） */
  const [sessionKey, setSessionKey] = useState<string | null>(null);
  /** 自定义伪头参数（{} = 默认） */
  const [headerConfig, setHeaderConfig] = useState<Partial<MvmzHeaderConfig>>({});
  const [showKeyPanel, setShowKeyPanel] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [showStats, setShowStats] = useState(false);
  /** 正在切换的路径；切换期间立即清空旧目录，避免误看/误导出旧资产 */
  const [loadingPath, setLoadingPath] = useState<string | null>(null);
  const loadRequestRef = useRef(0);
  const exportActiveRef = useRef(false);
  const closeAbout = useCallback(() => setShowAbout(false), []);
  const closeStats = useCallback(() => setShowStats(false), []);

  useEffect(() => {
    return () => {
      ++loadRequestRef.current;
      void rm?.cancelIndex?.().catch(() => undefined);
      void rm?.cancelExport?.().catch(() => undefined);
    };
  }, []);

  /** 实际生效的密钥：手动优先，其次自动 */
  const effectiveKey = sessionKey ?? index?.encryptionKey ?? null;
  const keySource: 'manual' | 'auto' | 'none' =
    sessionKey !== null ? 'manual' : index?.encryptionKey ? 'auto' : 'none';

  const loadPath = useCallback(async (path: string, kind: RecentEntry['kind']) => {
    const requestId = ++loadRequestRef.current;
    setLoadingPath(path);
    setIndex(null);
    setCurrentSource(null);
    setShowStats(false);
    setSelected(null);
    setSelectedIds(new Set());
    setMenu(null);
    setFilterText('');
    setFilterType('all');
    setEncryptionFilter('all');
    setError(null);
    setNotice(null);
    // 密钥与伪头都是"每个游戏一份"的状态，换游戏必须重置，避免用旧密钥静默解出新坏文件
    setSessionKey(null);
    setHeaderConfig({});

    try {
      const api = assertRm();
      await api.cancelIndex?.();
      const next = await api.indexPath({ path });
      // 连续打开多个目录时，只允许最后一次请求更新界面
      if (requestId !== loadRequestRef.current) return;
      setIndex(next);
      const source = { path, kind, openedAt: Date.now() };
      setCurrentSource(source);
      setRecentEntries((current) => {
        const updated = addRecentEntry(current, path, kind, source.openedAt);
        saveRecentEntries(updated);
        return updated;
      });
    } catch (e) {
      if (requestId === loadRequestRef.current) {
        setError(formatError(e, t));
      }
    } finally {
      if (requestId === loadRequestRef.current) setLoadingPath(null);
    }
  }, [t]);

  const openDirectory = useCallback(async () => {
    try {
      const r = await assertRm().openDirectoryDialog();
      if (r.canceled || !r.path) return;
      await loadPath(r.path, 'directory');
    } catch (e) {
      setError(formatError(e, t));
    }
  }, [loadPath, t]);

  const openArchive = useCallback(async () => {
    try {
      const r = await assertRm().openFileDialog();
      if (r.canceled || !r.path) return;
      await loadPath(r.path, 'archive');
    } catch (e) {
      setError(formatError(e, t));
    }
  }, [loadPath, t]);

  const reloadCurrent = useCallback(async () => {
    if (!currentSource || exporting || loadingPath) return;
    await loadPath(currentSource.path, currentSource.kind);
  }, [currentSource, exporting, loadingPath, loadPath]);

  const openRecent = useCallback(async (entry: RecentEntry) => {
    if (exporting || loadingPath) return;
    await loadPath(entry.path, entry.kind);
  }, [exporting, loadingPath, loadPath]);

  const clearRecent = useCallback(() => {
    clearStoredRecentEntries();
    setRecentEntries([]);
  }, []);

  const clearFilters = useCallback(() => {
    setFilterText('');
    setFilterType('all');
    setEncryptionFilter('all');
  }, []);

  const exitApp = useCallback(async () => {
    if (exportActiveRef.current || exporting) {
      setNotice(t('status.exitDuringExport'));
      return;
    }
    if (!rm) {
      setNotice(t('status.exitDesktopOnly'));
      return;
    }
    try {
      await rm.cancelIndex?.();
      await getCurrentWindow().close();
    } catch (e) {
      setError(formatError(e, t));
    }
  }, [exporting, t]);

  const filtered = useMemo(() => {
    if (!index) return [];
    const kw = filterText.trim().toLowerCase();
    return index.assets.filter(
      (a) =>
        (filterType === 'all' || a.type === filterType) &&
        (encryptionFilter === 'all' ||
          (encryptionFilter === 'encrypted' ? a.encrypted : !a.encrypted)) &&
        (!kw || a.name.toLowerCase().includes(kw) || a.container.toLowerCase().includes(kw))
    );
  }, [index, filterText, filterType, encryptionFilter]);

  /** 选择集对应的资产对象 */
  const selection = useMemo(() => {
    if (!index) return [];
    return index.assets.filter((a) => selectedIds.has(a.id));
  }, [index, selectedIds]);

  // ---- 导出 ----

  const doExport = useCallback(
    async (targets: AssetEntry[]) => {
      if (targets.length === 0 || exportActiveRef.current) return;
      const api = assertRm();
      const dir = await api.openDirectoryDialog({ title: `导出 ${targets.length} 项到…` });
      if (dir.canceled || !dir.path || !index || exportActiveRef.current) return;
      exportActiveRef.current = true;
      setExporting({ done: 0, total: targets.length });
      setNotice(null);
      setError(null);
      const unsubscribe = api.onExportProgress((progress) => {
        setExporting((current) => (current ? { ...progress, cancelling: current.cancelling } : current));
      });
      try {
        const result = await api.exportAssets({
          assets: targets,
          targetDir: dir.path,
          engine: index.engine,
          encryptionKey: effectiveKey,
          headerConfig
        });
        const errors =
          result.failed.slice(0, 3).map((failure) => formatError(failure.error, t)).join('；') +
          (result.failed.length > 3 ? '…' : '');
        if (result.cancelled) {
          setNotice(
            result.failed.length === 0
              ? t('status.exportCancelled', { n: result.ok, dir: dir.path })
              : t('status.exportCancelledPartial', {
                  ok: result.ok,
                  fail: result.failed.length,
                  errors
                })
          );
        } else if (result.failed.length === 0) {
          setNotice(t('status.exportDone', { n: result.ok, dir: dir.path }));
        } else {
          setNotice(t('status.exportPartial', { ok: result.ok, fail: result.failed.length, errors }));
        }
      } catch (e) {
        setError(formatError(e, t));
      } finally {
        unsubscribe();
        exportActiveRef.current = false;
        setExporting(null);
      }
    },
    [index, effectiveKey, headerConfig, t]
  );

  const cancelExport = useCallback(async () => {
    setExporting((current) => (current ? { ...current, cancelling: true } : current));
    try {
      await assertRm().cancelExport?.();
    } catch (e) {
      setError(formatError(e, t));
    }
  }, [t]);

  // ---- 列表交互 ----

  const handleRowClick = useCallback((asset: AssetEntry, ids: ReadonlySet<string>) => {
    setSelected(asset);
    setSelectedIds(ids);
  }, []);

  const handleRowContextMenu = useCallback(
    (asset: AssetEntry, ids: ReadonlySet<string>, x: number, y: number) => {
      setSelected(asset);
      setSelectedIds(ids);
      setMenu({ x, y, asset });
    },
    []
  );

  const menuItems: MenuItem[] = useMemo(() => {
    if (!menu) return [];
    const targets = selection.length > 0 ? selection : [menu.asset];
    return [
      {
        label: t('menu.exportSelected', { n: targets.length }),
        onClick: () => void doExport(targets)
      },
      {
        label: t('menu.exportFiltered', { n: filtered.length }),
        onClick: () => void doExport(filtered),
        disabled: filtered.length === 0
      },
      {
        label: t('menu.showInFolder'),
        onClick: () => {
          if (menu.asset.source.kind === 'fs') {
            void assertRm()
              .showInFolder(menu.asset.source.absPath)
              .catch((e) => setError(formatError(e, t)));
          }
        },
        disabled: menu.asset.source.kind !== 'fs'
      },
      {
        label: t('menu.copyName'),
        onClick: () => void navigator.clipboard.writeText(menu.asset.name)
      }
    ];
  }, [menu, selection, filtered, doExport, t]);

  // 通知 15 秒后自动消失
  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(null), 15000);
    return () => clearTimeout(t);
  }, [notice]);

  return (
    <div className="app">
      <MainMenuBar
        selectedCount={selection.length}
        filteredCount={filtered.length}
        totalCount={index?.assets.length ?? 0}
        canOpen={!exporting && !loadingPath}
        canReload={Boolean(currentSource && !exporting && !loadingPath)}
        canExportSelected={selection.length > 0 && !exporting}
        canExportFiltered={filtered.length > 0 && !exporting}
        canExportAll={Boolean(index?.assets.length && !exporting)}
        canCancelExport={Boolean(exporting && !exporting.cancelling && rm?.cancelExport)}
        canClearFilters={Boolean(filterText || filterType !== 'all' || encryptionFilter !== 'all')}
        canShowStats={Boolean(index)}
        cancellingExport={Boolean(exporting?.cancelling)}
        filterType={filterType}
        encryptionFilter={encryptionFilter}
        recentEntries={recentEntries}
        onOpenDirectory={openDirectory}
        onOpenArchive={openArchive}
        onReload={() => void reloadCurrent()}
        onOpenRecent={(entry) => void openRecent(entry)}
        onClearRecent={clearRecent}
        onExit={() => void exitApp()}
        onExportSelected={() => void doExport(selection)}
        onExportFiltered={() => void doExport(filtered)}
        onExportAll={() => void doExport(index?.assets ?? [])}
        onCancelExport={() => void cancelExport()}
        onFilterTypeChange={setFilterType}
        onEncryptionFilterChange={setEncryptionFilter}
        onClearFilters={clearFilters}
        onOpenKeyPanel={() => setShowKeyPanel(true)}
        onOpenStats={() => setShowStats(true)}
        onOpenAbout={() => setShowAbout(true)}
      />
      <div className="tab-bar">
        <button
          className={tab === 'list' ? 'tab active' : 'tab'}
          onClick={() => setTab('list')}
        >
          {t('tabs.assetList')}
        </button>
        <button
          className={tab === 'classes' ? 'tab active' : 'tab'}
          onClick={() => setTab('classes')}
        >
          {t('tabs.assetClasses')}
        </button>
      </div>
      <FilterBar
        text={filterText}
        type={filterType}
        encryption={encryptionFilter}
        onTextChange={setFilterText}
        onTypeChange={setFilterType}
        onEncryptionChange={setEncryptionFilter}
      />
      <div className="main-split">
        {tab === 'list' ? (
          <AssetList
            key={`list:${index?.root ?? 'none'}`}
            assets={filtered}
            selectedId={selected?.id ?? null}
            selectedIds={selectedIds}
            onRowClick={handleRowClick}
            onRowContextMenu={handleRowContextMenu}
          />
        ) : (
          <AssetTree
            key={`tree:${index?.root ?? 'none'}`}
            assets={filtered}
            selectedId={selected?.id ?? null}
            onSelect={(a) => {
              setSelected(a);
              setSelectedIds(new Set([a.id]));
            }}
          />
        )}
        <PreviewPanel
          asset={selected}
          engine={index?.engine ?? 'unknown'}
          encryptionKey={effectiveKey}
          headerConfig={headerConfig}
        />
      </div>
      <div className="status-bar">
        {exporting && (
          <span className="export-progress">
            {t('status.exporting', { done: exporting.done, total: exporting.total })}
            <span className="progress-track">
              <span
                className="progress-fill"
                style={{ width: `${(exporting.done / Math.max(exporting.total, 1)) * 100}%` }}
              />
            </span>
            {rm?.cancelExport && (
              <button className="btn-secondary" onClick={() => void cancelExport()} disabled={exporting.cancelling}>
                {exporting.cancelling ? t('status.cancelling') : t('status.cancelExport')}
              </button>
            )}
            {notice && <span className="status-warn">{notice}</span>}
          </span>
        )}
        {!exporting && loadingPath && (
          <span>{t('status.loadingPath', { path: loadingPath })}</span>
        )}
        {!exporting && !loadingPath && error && <span className="status-error">⚠ {error}</span>}
        {!exporting && !loadingPath && !error && notice && <span className="status-notice">{notice}</span>}
        {!exporting && !loadingPath && !error && !notice && index && (
          <span>
            {index.engine.toUpperCase()} · {t('status.total', { n: index.assets.length })} ·{' '}
            {t('status.filtered', { n: filtered.length })}
            {selection.length > 1 ? ` · ${t('status.multiSelected', { n: selection.length })}` : ''}
            {effectiveKey
              ? ` · ${t('status.keyAcquired', { source: keySource === 'manual' ? t('status.keyManual') : t('status.keyAuto') })}`
              : ` · ${t('status.noKey')}`}
            {Object.keys(headerConfig).length > 0 ? ` · ${t('status.customHeader')}` : ''}
            {index.warnings.map((warning, i) => (
              <span key={`${typeof warning === 'string' ? warning : warning.code}:${i}`} className="status-warn">
                {' · '}{formatWarning(warning, t)}
              </span>
            ))}
          </span>
        )}
        {!exporting && !loadingPath && !error && !notice && !index && (
          <span>{t('status.notLoaded')}</span>
        )}
      </div>
      {menu && <ContextMenu x={menu.x} y={menu.y} items={menuItems} onClose={() => setMenu(null)} />}
      {showKeyPanel && (
        <KeyPanel
          autoKey={index?.encryptionKey ?? null}
          sessionKey={sessionKey}
          headerConfig={headerConfig}
          onSave={(key, cfg) => {
            setSessionKey(key);
            setHeaderConfig(cfg);
            setError(null);
            setNotice(
              key
                ? t('status.keyAcquired', { source: t('status.keyManual') })
                : t('status.keyAcquired', { source: t('status.keyAuto') })
            );
          }}
          onClose={() => setShowKeyPanel(false)}
        />
      )}
      {showStats && index && (
        <StatsDialog index={index} filteredCount={filtered.length} onClose={closeStats} />
      )}
      {showAbout && <AboutDialog onClose={closeAbout} />}
    </div>
  );
}
