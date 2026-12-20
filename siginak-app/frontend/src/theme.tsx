import { createContext, useContext } from 'react';

export type ThemeMode = 'dark' | 'light';

export const ThemeContext = createContext<{
  theme: ThemeMode;
  setTheme: (next: ThemeMode) => void;
  toggleTheme: () => void;
}>({
  theme: 'dark',
  setTheme: () => {},
  toggleTheme: () => {},
});

export function useTheme() {
  return useContext(ThemeContext);
}

