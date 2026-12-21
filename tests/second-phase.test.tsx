import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server.browser';
import { describe, expect, it } from 'vitest';
import StatsDialog from '../src/renderer/src/components/StatsDialog';
import { I18nProvider } from '../src/renderer/src/i18n';
import { addRecentEntry, MAX_RECENT_ENTRIES, type RecentEntry } from '../src/renderer/src/recent';
import type { IndexResult } from '../src/shared/types';

const index: IndexResult = {
  engine: 'mv',
  root: 'C:/Games/Demo',
  encryptionKey: null,
  warnings: [],
  assets: [
    {
      id: 'image', name: 'Actor1.rpgmvp', container: 'www/img', type: 'texture',
      ext: 'rpgmvp', size: 1024, encrypted: true,
      source: { kind: 'fs', absPath: 'C:/Games/Demo/www/img/Actor1.rpgmvp' }
    },
    {
      id: 'audio', name: 'Theme.ogg', container: 'www/audio', type: 'audio',
      ext: 'ogg', size: 2048, encrypted: false,
      source: { kind: 'fs', absPath: 'C:/Games/Demo/www/audio/Theme.ogg' }
    },
    {
      id: 'data', name: 'Map001.json', container: 'www/data', type: 'data',
      ext: 'json', size: 10, encrypted: true,
      source: { kind: 'fs', absPath: 'C:/Games/Demo/www/data/Map001.json' }
    }
  ]
};

describe('second-phase recent items and statistics', () => {
  it('deduplicates Windows paths without storing duplicate entries', () => {
    const entries: RecentEntry[] = [
      { path: 'C:\\Games\\Demo', kind: 'directory', openedAt: 100 }
    ];
    const updated = addRecentEntry(entries, 'C:/Games/Demo', 'archive', 200);
    expect(updated.length).toBe(1);
    expect(updated[0].kind).toBe('archive');
    expect(updated[0].openedAt).toBe(200);
    expect(entries[0].kind).toBe('directory');
  });

  it('keeps only the ten most recent non-empty paths', () => {
    let entries: RecentEntry[] = [];
    for (let i = 0; i < 12; i += 1) {
      entries = addRecentEntry(entries, `C:/Games/Game-${i}`, 'directory', i);
    }
    expect(entries.length).toBe(MAX_RECENT_ENTRIES);
    expect(entries[0].path).toBe('C:/Games/Game-11');
    expect(entries.some((entry) => entry.path === 'C:/Games/Game-0')).toBe(false);
    expect(addRecentEntry(entries, '  ', 'directory', 99)).toEqual(entries);
  });

  it('renders totals, encryption counts and per-type statistics', () => {
    const html = renderToStaticMarkup(
      <I18nProvider>
        <StatsDialog index={index} filteredCount={2} onClose={() => undefined} />
      </I18nProvider>
    );
    expect(html.includes('role="dialog"')).toBe(true);
    expect(html.includes('资源统计')).toBe(true);
    expect(html.includes('资源总数：3')).toBe(true);
    expect(html.includes('筛选后：2')).toBe(true);
    expect(html.includes('加密：2')).toBe(true);
    expect(html.includes('未加密：1')).toBe(true);
    expect(html.includes('原始总大小：3.0 KB')).toBe(true);
    expect(html.includes('<td>图片</td><td>1</td><td>1.0 KB</td>')).toBe(true);
    expect(html.includes('<td>音频</td><td>1</td><td>2.0 KB</td>')).toBe(true);
  });
});
