import React, { type ComponentProps } from 'react';
import { renderToStaticMarkup } from 'react-dom/server.browser';
import { describe, expect, it } from 'vitest';
import MainMenuBar from '../src/renderer/src/components/MainMenuBar';
import { I18nProvider } from '../src/renderer/src/i18n';
import { ThemeProvider } from '../src/renderer/src/theme';

const defaultProps: ComponentProps<typeof MainMenuBar> = {
  selectedCount: 0,
  filteredCount: 8,
  totalCount: 12,
  canOpen: true,
  canReload: true,
  canExportSelected: false,
  canExportFiltered: true,
  canExportAll: true,
  canCancelExport: false,
  canClearFilters: true,
  canShowStats: true,
  cancellingExport: false,
  filterType: 'audio',
  encryptionFilter: 'encrypted',
  recentEntries: [
    { path: 'C:/Games/Example', kind: 'directory', openedAt: 100 },
    { path: 'C:/Games/Example/Game.rgss3a', kind: 'archive', openedAt: 99 }
  ],
  onOpenDirectory: () => undefined,
  onOpenArchive: () => undefined,
  onReload: () => undefined,
  onOpenRecent: () => undefined,
  onClearRecent: () => undefined,
  onExit: () => undefined,
  onExportSelected: () => undefined,
  onExportFiltered: () => undefined,
  onExportAll: () => undefined,
  onCancelExport: () => undefined,
  onFilterTypeChange: () => undefined,
  onEncryptionFilterChange: () => undefined,
  onClearFilters: () => undefined,
  onOpenKeyPanel: () => undefined,
  onOpenStats: () => undefined,
  onOpenAbout: () => undefined
};

function render(props: Partial<ComponentProps<typeof MainMenuBar>> = {}): string {
  return renderToStaticMarkup(
    <I18nProvider>
      <ThemeProvider>
        <MainMenuBar {...defaultProps} {...props} />
      </ThemeProvider>
    </I18nProvider>
  );
}

function buttonTag(html: string, id: string): string {
  const idPosition = html.indexOf(`id="${id}"`);
  const start = html.lastIndexOf('<button', idPosition);
  const end = html.indexOf('>', idPosition);
  return html.slice(start, end + 1);
}

describe('React classic main menu bar', () => {
  it('renders the six planned top-level menus with menubar semantics', () => {
    const html = render();
    expect(html.includes('role="menubar"')).toBe(true);
    expect(html.includes('aria-label="应用程序菜单"')).toBe(true);
    expect(html.match(/main-menu-top-button/g)?.length).toBe(6);
    for (const label of ['文件', '选项', '工具', '导出', '过滤类型', '帮助']) {
      expect(html.includes(`>${label}</button>`)).toBe(true);
    }
    expect(html.includes('aria-haspopup="menu"')).toBe(true);
    expect(html.includes('aria-expanded="false"')).toBe(true);
  });

  it('includes the second-phase commands without a close-current-game item', () => {
    const html = render();
    for (const label of [
      '打开游戏目录…', '打开 RGSSAD 归档…', '重新加载当前游戏', '最近打开',
      '清空最近记录', '退出', '密钥与解密设置…', '资源统计…', '关于 RM Studio'
    ]) {
      expect(html.includes(label)).toBe(true);
    }
    expect(html.includes('导出全部资源（12）…')).toBe(true);
    expect(html.includes('关闭当前游戏')).toBe(false);
    expect(html.includes('导出选项')).toBe(false);
  });

  it('renders all three themes with light as the default selection', () => {
    const html = render();
    expect(html.includes('白色（默认）')).toBe(true);
    expect(html.includes('黑色')).toBe(true);
    expect(html.includes('深蓝色（现有）')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-theme-light').includes('aria-checked="true"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-theme-dark').includes('aria-checked="false"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-theme-blue').includes('aria-checked="false"')).toBe(true);
  });

  it('disables export commands from the existing selection and task state', () => {
    const html = render();
    expect(html.includes('导出选中项（0）…')).toBe(true);
    expect(html.includes('导出当前筛选结果（8）…')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-export-selected').includes('disabled')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-export-filtered').includes('disabled')).toBe(false);
    expect(buttonTag(html, 'main-menu-item-export-all').includes('disabled')).toBe(false);
    expect(buttonTag(html, 'main-menu-item-cancel-export').includes('disabled')).toBe(true);

    const exporting = render({
      selectedCount: 3,
      canExportSelected: true,
      canExportAll: false,
      canCancelExport: true
    });
    expect(exporting.includes('导出选中项（3）…')).toBe(true);
    expect(buttonTag(exporting, 'main-menu-item-export-selected').includes('disabled')).toBe(false);
    expect(buttonTag(exporting, 'main-menu-item-export-all').includes('disabled')).toBe(true);
    expect(buttonTag(exporting, 'main-menu-item-cancel-export').includes('disabled')).toBe(false);
  });

  it('uses radio states for language, resource type and encryption filters', () => {
    const html = render();
    expect(buttonTag(html, 'main-menu-item-language-zh').includes('aria-checked="true"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-language-en').includes('aria-checked="false"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-filter-audio').includes('aria-checked="true"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-filter-texture').includes('aria-checked="false"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-encryption-encrypted').includes('aria-checked="true"')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-encryption-plain').includes('aria-checked="false"')).toBe(true);
    expect(html.includes('role="menuitemradio"')).toBe(true);
    expect(html.includes('role="separator"')).toBe(true);
  });

  it('renders recent paths and handles an empty recent list', () => {
    const html = render();
    expect(html.includes('C:/Games/Example')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-recent-clear').includes('disabled')).toBe(false);

    const empty = render({ recentEntries: [] });
    expect(empty.includes('（无最近记录）')).toBe(true);
    expect(buttonTag(empty, 'main-menu-item-recent-clear').includes('disabled')).toBe(true);
  });

  it('disables loading commands while another task is active', () => {
    const html = render({ canOpen: false, canReload: false });
    expect(buttonTag(html, 'main-menu-item-open-directory').includes('disabled')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-open-archive').includes('disabled')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-reload').includes('disabled')).toBe(true);
    expect(buttonTag(html, 'main-menu-item-recent-directory-100').includes('disabled')).toBe(true);
  });
});
