import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useState,
  type ReactNode
} from 'react';

export type Theme = 'light' | 'dark' | 'blue';

interface ThemeContextValue {
  theme: Theme;
  setTheme(theme: Theme): void;
}

const STORAGE_KEY = 'rm-studio-theme';
const ThemeContext = createContext<ThemeContextValue | null>(null);
const useThemeLayoutEffect = typeof document === 'undefined' ? useEffect : useLayoutEffect;

function detectInitialTheme(): Theme {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === 'light' || saved === 'dark' || saved === 'blue') return saved;
  } catch {
    /* 无法读取本地设置时使用白色默认主题。 */
  }
  return 'light';
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setThemeState] = useState<Theme>(detectInitialTheme);

  useThemeLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme === 'light' ? 'light' : 'dark';
  }, [theme]);

  const setTheme = useCallback((next: Theme) => {
    setThemeState(next);
    try {
      localStorage.setItem(STORAGE_KEY, next);
    } catch {
      /* 持久化失败不影响本次会话切换。 */
    }
  }, []);

  return <ThemeContext.Provider value={{ theme, setTheme }}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const context = useContext(ThemeContext);
  if (!context) throw new Error('useTheme 必须在 <ThemeProvider> 内使用');
  return context;
}
