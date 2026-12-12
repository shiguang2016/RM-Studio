/**
 * 极简 i18n：React Context + 点路径取值 + {var} 插值。
 * 语言偏好持久化到 localStorage；首次运行跟随系统语言（zh* → 简体中文，否则英语）。
 *
 * 用法：
 *   const { t, lang, setLang } = useI18n();
 *   <button>{t('toolbar.openDirectory')}</button>
 *   <span>{t('menu.exportSelected', { n: 3 })}</span>
 */
import { createContext, useCallback, useContext, useState, type ReactNode } from 'react';
import { messages, type Messages } from './messages';

export type Lang = 'zh' | 'en';

const STORAGE_KEY = 'rm-studio-lang';

export interface I18n {
  lang: Lang;
  setLang(lang: Lang): void;
  /** 按点路径取文案，支持 {var} 插值；找不到时原样返回 path（开发期肉眼可见） */
  t(path: string, vars?: Record<string, string | number>): string;
}

const I18nContext = createContext<I18n | null>(null);

function detectInitialLang(): Lang {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === 'zh' || saved === 'en') return saved;
  } catch {
    /* 隐私模式等场景下 localStorage 不可用，退回系统语言 */
  }
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh' : 'en';
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(detectInitialLang);

  const setLang = useCallback((l: Lang) => {
    setLangState(l);
    try {
      localStorage.setItem(STORAGE_KEY, l);
    } catch {
      /* 持久化失败不影响本次会话 */
    }
  }, []);

  const t = useCallback(
    (path: string, vars?: Record<string, string | number>): string => {
      let cur: unknown = messages[lang] as Messages;
      for (const seg of path.split('.')) {
        if (cur === null || typeof cur !== 'object') {
          cur = undefined;
          break;
        }
        cur = (cur as Record<string, unknown>)[seg];
      }
      let s = typeof cur === 'string' ? cur : path;
      if (vars) {
        for (const [k, v] of Object.entries(vars)) {
          s = s.split(`{${k}}`).join(String(v));
        }
      }
      return s;
    },
    [lang]
  );

  return <I18nContext.Provider value={{ lang, setLang, t }}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18n {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error('useI18n 必须在 <I18nProvider> 内使用');
  return ctx;
}
