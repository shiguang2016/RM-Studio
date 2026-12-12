import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server.browser';
import { describe, expect, it } from 'vitest';
import AboutDialog from '../src/renderer/src/components/AboutDialog';
import Toolbar from '../src/renderer/src/components/Toolbar';
import { I18nProvider } from '../src/renderer/src/i18n';
import { messages } from '../src/renderer/src/i18n/messages';

function render(node: React.ReactNode): string {
  return renderToStaticMarkup(<I18nProvider>{node}</I18nProvider>);
}

describe('React about dialog and toolbar', () => {
  it('renders an About action in the existing toolbar', () => {
    const html = render(
      <Toolbar
        index={null}
        canExport={false}
        effectiveKey={null}
        keySource="none"
        customHeader={false}
        onOpenDirectory={() => undefined}
        onOpenArchive={() => undefined}
        onExportAll={() => undefined}
        onOpenKeyPanel={() => undefined}
        onOpenAbout={() => undefined}
      />
    );
    expect(html.includes('class="toolbar-about"')).toBe(true);
    expect(html.includes('>关于</button>')).toBe(true);
  });

  it('renders product, package version, copyright and functional dialog actions', () => {
    const html = render(<AboutDialog onClose={() => undefined} />);
    expect(html.includes('role="dialog"')).toBe(true);
    expect(html.includes('aria-label="关于 RM Studio"')).toBe(true);
    expect(html.includes('RM Studio')).toBe(true);
    expect(html.includes('0.1.0')).toBe(true);
    expect(html.includes('x64')).toBe(true);
    expect(html.includes('© 2026 RM Studio contributors')).toBe(true);
    expect(html.includes('>许可证</button>')).toBe(true);
    expect(html.includes('>致谢</button>')).toBe(true);
    expect(html.includes('>确定</button>')).toBe(true);
    expect(html.includes('class="about-banner"')).toBe(true);
  });

  it('keeps URLs and email addresses out of all About copy', () => {
    for (const language of Object.values(messages)) {
      const copy = Object.values(language.about).join('\n');
      expect(/https?:\/\//i.test(copy)).toBe(false);
      expect(/mailto:/i.test(copy)).toBe(false);
      expect(/[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}/.test(copy)).toBe(false);
    }
    const html = render(<AboutDialog onClose={() => undefined} />);
    expect(html.includes('<a')).toBe(false);
    expect(/https?:\/\//i.test(html)).toBe(false);
    expect(/[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}/.test(html)).toBe(false);
  });
});
