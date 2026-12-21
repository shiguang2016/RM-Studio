import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AssetType, EncryptionFilter } from '../../../shared/types';
import { useI18n } from '../i18n';
import type { RecentEntry } from '../recent';
import { useTheme } from '../theme';

interface Props {
  selectedCount: number;
  filteredCount: number;
  totalCount: number;
  canOpen: boolean;
  canReload: boolean;
  canExportSelected: boolean;
  canExportFiltered: boolean;
  canExportAll: boolean;
  canCancelExport: boolean;
  canClearFilters: boolean;
  canShowStats: boolean;
  cancellingExport: boolean;
  filterType: AssetType | 'all';
  encryptionFilter: EncryptionFilter;
  recentEntries: RecentEntry[];
  onOpenDirectory(): void;
  onOpenArchive(): void;
  onReload(): void;
  onOpenRecent(entry: RecentEntry): void;
  onClearRecent(): void;
  onExit(): void;
  onExportSelected(): void;
  onExportFiltered(): void;
  onExportAll(): void;
  onCancelExport(): void;
  onFilterTypeChange(value: AssetType | 'all'): void;
  onEncryptionFilterChange(value: EncryptionFilter): void;
  onClearFilters(): void;
  onOpenKeyPanel(): void;
  onOpenStats(): void;
  onOpenAbout(): void;
}

interface MenuItem {
  kind: 'item';
  id: string;
  label: string;
  disabled?: boolean;
  checked?: boolean;
  onSelect?: () => void;
  children?: MenuItem[];
}

interface MenuSeparator {
  kind: 'separator';
  id: string;
}

type MenuEntry = MenuItem | MenuSeparator;

interface TopMenu {
  id: string;
  label: string;
  entries: MenuEntry[];
}

const SUBMENU_CLOSE_DELAY_MS = 400;

const FILTER_TYPES: Array<{ value: AssetType | 'all'; labelKey: string }> = [
  { value: 'all', labelKey: 'filter.all' },
  { value: 'texture', labelKey: 'filter.texture' },
  { value: 'audio', labelKey: 'filter.audio' },
  { value: 'video', labelKey: 'filter.video' },
  { value: 'data', labelKey: 'filter.data' },
  { value: 'font', labelKey: 'filter.font' },
  { value: 'archive', labelKey: 'filter.archive' },
  { value: 'other', labelKey: 'filter.other' }
];

function menuButtons(menu: HTMLElement | null): HTMLButtonElement[] {
  if (!menu) return [];
  return Array.from(
    menu.querySelectorAll<HTMLButtonElement>(
      ':scope > .main-menu-entry > .main-menu-item:not(:disabled)'
    )
  );
}

/** AssetStudio 风格顶部菜单：只组织现有命令，不拥有业务状态。 */
export default function MainMenuBar(props: Props) {
  const { t, lang, setLang } = useI18n();
  const { theme, setTheme } = useTheme();
  const [openMenu, setOpenMenu] = useState<number | null>(null);
  const [openSubmenu, setOpenSubmenu] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const topRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const submenuCloseTimerRef = useRef<number | null>(null);

  const menus = useMemo<TopMenu[]>(() => [
    {
      id: 'file',
      label: t('mainMenu.file'),
      entries: [
        { kind: 'item', id: 'open-directory', label: t('mainMenu.openDirectory'), disabled: !props.canOpen, onSelect: props.onOpenDirectory },
        { kind: 'item', id: 'open-archive', label: t('mainMenu.openArchive'), disabled: !props.canOpen, onSelect: props.onOpenArchive },
        { kind: 'item', id: 'reload', label: t('mainMenu.reload'), disabled: !props.canReload, onSelect: props.onReload },
        {
          kind: 'item',
          id: 'recent',
          label: t('mainMenu.recent'),
          children: [
            ...(props.recentEntries.length > 0
              ? props.recentEntries.map((entry) => ({
                  kind: 'item' as const,
                  id: `recent-${entry.kind}-${entry.openedAt}`,
                  label: entry.path,
                  disabled: !props.canOpen,
                  onSelect: () => props.onOpenRecent(entry)
                }))
              : [{ kind: 'item' as const, id: 'recent-empty', label: t('mainMenu.recentEmpty'), disabled: true }]),
            {
              kind: 'item',
              id: 'recent-clear',
              label: t('mainMenu.clearRecent'),
              disabled: props.recentEntries.length === 0,
              onSelect: props.onClearRecent
            }
          ]
        },
        { kind: 'separator', id: 'file-separator' },
        { kind: 'item', id: 'exit', label: t('mainMenu.exit'), onSelect: props.onExit }
      ]
    },
    {
      id: 'options',
      label: t('mainMenu.options'),
      entries: [
        {
          kind: 'item',
          id: 'theme',
          label: t('mainMenu.theme'),
          children: [
            { kind: 'item', id: 'theme-light', label: t('mainMenu.themeLight'), checked: theme === 'light', onSelect: () => setTheme('light') },
            { kind: 'item', id: 'theme-dark', label: t('mainMenu.themeDark'), checked: theme === 'dark', onSelect: () => setTheme('dark') },
            { kind: 'item', id: 'theme-blue', label: t('mainMenu.themeBlue'), checked: theme === 'blue', onSelect: () => setTheme('blue') }
          ]
        },
        {
          kind: 'item',
          id: 'language',
          label: t('mainMenu.language'),
          children: [
            { kind: 'item', id: 'language-zh', label: '简体中文', checked: lang === 'zh', onSelect: () => setLang('zh') },
            { kind: 'item', id: 'language-en', label: 'English', checked: lang === 'en', onSelect: () => setLang('en') }
          ]
        }
      ]
    },
    {
      id: 'tools',
      label: t('mainMenu.tools'),
      entries: [
        { kind: 'item', id: 'key-settings', label: t('mainMenu.keySettings'), onSelect: props.onOpenKeyPanel },
        { kind: 'item', id: 'stats', label: t('mainMenu.stats'), disabled: !props.canShowStats, onSelect: props.onOpenStats }
      ]
    },
    {
      id: 'export',
      label: t('mainMenu.export'),
      entries: [
        {
          kind: 'item',
          id: 'export-selected',
          label: t('mainMenu.exportSelected', { n: props.selectedCount }),
          disabled: !props.canExportSelected,
          onSelect: props.onExportSelected
        },
        {
          kind: 'item',
          id: 'export-filtered',
          label: t('mainMenu.exportFiltered', { n: props.filteredCount }),
          disabled: !props.canExportFiltered,
          onSelect: props.onExportFiltered
        },
        {
          kind: 'item',
          id: 'export-all',
          label: t('mainMenu.exportAll', { n: props.totalCount }),
          disabled: !props.canExportAll,
          onSelect: props.onExportAll
        },
        { kind: 'separator', id: 'export-separator' },
        {
          kind: 'item',
          id: 'cancel-export',
          label: props.cancellingExport ? t('status.cancelling') : t('status.cancelExport'),
          disabled: !props.canCancelExport,
          onSelect: props.onCancelExport
        }
      ]
    },
    {
      id: 'filter-type',
      label: t('mainMenu.filterType'),
      entries: [
        ...FILTER_TYPES.map(({ value, labelKey }) => ({
          kind: 'item' as const,
          id: `filter-${value}`,
          label: t(labelKey),
          checked: props.filterType === value,
          onSelect: () => props.onFilterTypeChange(value)
        })),
        { kind: 'separator', id: 'encryption-separator' },
        {
          kind: 'item',
          id: 'encryption-all',
          label: t('filter.encryptionAll'),
          checked: props.encryptionFilter === 'all',
          onSelect: () => props.onEncryptionFilterChange('all')
        },
        {
          kind: 'item',
          id: 'encryption-encrypted',
          label: t('filter.encryptedOnly'),
          checked: props.encryptionFilter === 'encrypted',
          onSelect: () => props.onEncryptionFilterChange('encrypted')
        },
        {
          kind: 'item',
          id: 'encryption-plain',
          label: t('filter.plainOnly'),
          checked: props.encryptionFilter === 'plain',
          onSelect: () => props.onEncryptionFilterChange('plain')
        },
        { kind: 'separator', id: 'clear-filter-separator' },
        {
          kind: 'item',
          id: 'clear-filters',
          label: t('mainMenu.clearFilters'),
          disabled: !props.canClearFilters,
          onSelect: props.onClearFilters
        }
      ]
    },
    {
      id: 'help',
      label: t('mainMenu.help'),
      entries: [
        { kind: 'item', id: 'about', label: t('mainMenu.about'), onSelect: props.onOpenAbout }
      ]
    }
  ], [lang, props, setLang, setTheme, t, theme]);

  const clearSubmenuCloseTimer = useCallback(() => {
    if (submenuCloseTimerRef.current !== null) {
      window.clearTimeout(submenuCloseTimerRef.current);
      submenuCloseTimerRef.current = null;
    }
  }, []);

  const closeMenu = useCallback(() => {
    clearSubmenuCloseTimer();
    setOpenMenu(null);
    setOpenSubmenu(null);
  }, [clearSubmenuCloseTimer]);

  const openSubmenuImmediate = useCallback((itemId: string | null) => {
    clearSubmenuCloseTimer();
    setOpenSubmenu(itemId);
  }, [clearSubmenuCloseTimer]);

  const scheduleSubmenuChange = useCallback((nextItemId: string | null) => {
    clearSubmenuCloseTimer();
    submenuCloseTimerRef.current = window.setTimeout(() => {
      submenuCloseTimerRef.current = null;
      setOpenSubmenu(nextItemId);
    }, SUBMENU_CLOSE_DELAY_MS);
  }, [clearSubmenuCloseTimer]);

  const focusFirstItem = useCallback((menuId: string) => {
    window.setTimeout(() => menuButtons(document.getElementById(menuId))[0]?.focus(), 0);
  }, []);

  const openTop = useCallback((index: number, focusItems = false) => {
    clearSubmenuCloseTimer();
    setOpenMenu(index);
    setOpenSubmenu(null);
    if (focusItems) focusFirstItem(`main-menu-${menus[index].id}`);
  }, [clearSubmenuCloseTimer, focusFirstItem, menus]);

  useEffect(() => clearSubmenuCloseTimer, [clearSubmenuCloseTimer]);

  useEffect(() => {
    const onPointerDown = (event: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) closeMenu();
    };
    const onGlobalKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'F10' && event.key !== 'Alt') return;
      const target = event.target as HTMLElement | null;
      if (target?.matches('input, textarea, select, [contenteditable="true"]')) return;
      event.preventDefault();
      closeMenu();
      topRefs.current[0]?.focus();
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onGlobalKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onGlobalKeyDown);
    };
  }, [closeMenu]);

  const onTopKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
      event.preventDefault();
      const delta = event.key === 'ArrowRight' ? 1 : -1;
      const next = (index + delta + menus.length) % menus.length;
      if (openMenu !== null) openTop(next);
      else topRefs.current[next]?.focus();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      openTop(index, true);
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      if (openMenu === index) closeMenu();
      else openTop(index, true);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeMenu();
    }
  };

  const onMenuKeyDown = (
    event: React.KeyboardEvent<HTMLDivElement>,
    topIndex: number,
    menuId: string,
    parentId?: string
  ) => {
    const items = menuButtons(document.getElementById(menuId));
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const delta = event.key === 'ArrowDown' ? 1 : -1;
      const next = current < 0 ? 0 : (current + delta + items.length) % items.length;
      items[next]?.focus();
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      items[event.key === 'Home' ? 0 : items.length - 1]?.focus();
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      const active = document.activeElement as HTMLElement | null;
      const submenuId = active?.dataset.submenuId;
      if (submenuId) {
        openSubmenuImmediate(active.dataset.submenuOwner ?? null);
        focusFirstItem(submenuId);
      } else {
        openTop((topIndex + 1) % menus.length, true);
      }
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      if (parentId) {
        openSubmenuImmediate(null);
        document.getElementById(parentId)?.focus();
      } else {
        openTop((topIndex - 1 + menus.length) % menus.length, true);
      }
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeMenu();
      topRefs.current[topIndex]?.focus();
    } else if (event.key === 'Tab') {
      closeMenu();
    }
  };

  const renderItem = (item: MenuItem, topIndex: number, submenu = false): React.ReactNode => {
    const id = `main-menu-item-${item.id}`;
    const submenuId = `main-menu-submenu-${item.id}`;
    const hasChildren = Boolean(item.children?.length);
    return (
      <div
        className={hasChildren ? 'main-menu-entry has-children' : 'main-menu-entry'}
        key={item.id}
        onMouseEnter={() => {
          if (submenu) {
            if (hasChildren) openSubmenuImmediate(item.id);
            return;
          }
          if (openSubmenu === null) {
            if (hasChildren) openSubmenuImmediate(item.id);
            return;
          }
          if (openSubmenu !== item.id) {
            scheduleSubmenuChange(hasChildren ? item.id : null);
          }
        }}
      >
        <button
          id={id}
          type="button"
          role={item.checked === undefined ? 'menuitem' : 'menuitemradio'}
          className="main-menu-item"
          title={item.label}
          disabled={item.disabled}
          tabIndex={-1}
          aria-checked={item.checked}
          aria-haspopup={hasChildren ? 'menu' : undefined}
          aria-expanded={hasChildren ? openSubmenu === item.id : undefined}
          aria-controls={hasChildren ? submenuId : undefined}
          data-submenu-id={hasChildren ? submenuId : undefined}
          data-submenu-owner={hasChildren ? item.id : undefined}
          onClick={() => {
            if (hasChildren) {
              openSubmenuImmediate(openSubmenu === item.id ? null : item.id);
              return;
            }
            closeMenu();
            item.onSelect?.();
          }}
        >
          <span className="main-menu-check" aria-hidden="true">{item.checked ? '✓' : ''}</span>
          <span className="main-menu-label">{item.label}</span>
          <span className="main-menu-arrow" aria-hidden="true">{hasChildren ? '▸' : ''}</span>
        </button>
        {hasChildren && (
          <div
            id={submenuId}
            role="menu"
            aria-label={item.label}
            className={submenu ? 'main-menu-dropdown main-menu-submenu nested' : 'main-menu-dropdown main-menu-submenu'}
            hidden={openSubmenu !== item.id}
            onMouseEnter={clearSubmenuCloseTimer}
            onKeyDown={(event) => onMenuKeyDown(event, topIndex, submenuId, id)}
          >
            {item.children!.map((child) => renderItem(child, topIndex, true))}
          </div>
        )}
      </div>
    );
  };

  return (
    <div className="main-menu-bar" role="menubar" aria-label={t('mainMenu.application')} ref={rootRef}>
      {menus.map((menu, index) => {
        const menuId = `main-menu-${menu.id}`;
        return (
          <div
            className={index === menus.length - 1 ? 'main-menu-top main-menu-top-last' : 'main-menu-top'}
            key={menu.id}
            onMouseEnter={() => {
              if (openMenu !== null && openMenu !== index) openTop(index);
            }}
          >
            <button
              ref={(node) => { topRefs.current[index] = node; }}
              type="button"
              role="menuitem"
              className={openMenu === index ? 'main-menu-top-button open' : 'main-menu-top-button'}
              tabIndex={index === 0 ? 0 : -1}
              aria-haspopup="menu"
              aria-expanded={openMenu === index}
              aria-controls={menuId}
              onClick={() => {
                if (openMenu === index) closeMenu();
                else openTop(index);
              }}
              onKeyDown={(event) => onTopKeyDown(event, index)}
            >
              {menu.label}
            </button>
            <div
              id={menuId}
              role="menu"
              aria-label={menu.label}
              className="main-menu-dropdown"
              hidden={openMenu !== index}
              onKeyDown={(event) => onMenuKeyDown(event, index, menuId)}
            >
              {menu.entries.map((entry) => entry.kind === 'separator' ? (
                <div className="main-menu-separator" role="separator" key={entry.id} />
              ) : renderItem(entry, index))}
            </div>
          </div>
        );
      })}
    </div>
  );
}
