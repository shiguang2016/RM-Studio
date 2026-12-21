import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server.browser';
import { describe, expect, it } from 'vitest';
import App from '../src/renderer/src/App';
import { I18nProvider } from '../src/renderer/src/i18n';
import { ThemeProvider } from '../src/renderer/src/theme';

describe('React application layout', () => {
  it('uses the main menu without rendering the migrated legacy toolbar', () => {
    const html = renderToStaticMarkup(
      <I18nProvider>
        <ThemeProvider>
          <App />
        </ThemeProvider>
      </I18nProvider>
    );

    expect(html.includes('class="main-menu-bar"')).toBe(true);
    expect(html.includes('class="toolbar"')).toBe(false);
    expect(html.includes('class="toolbar-about"')).toBe(false);
    expect(html.includes('class="toolbar-lang"')).toBe(false);
  });
});
