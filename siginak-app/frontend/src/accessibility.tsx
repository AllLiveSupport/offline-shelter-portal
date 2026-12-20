import { createContext, useContext } from 'react';

export type FontScaleMode = 'normal' | 'large' | 'xlarge';

export interface A11yState {
  fontScale: FontScaleMode;
  highContrast: boolean;
  ttsAssist: boolean;
  liveAnnouncement: string;
  setFontScale: (next: FontScaleMode) => void;
  setHighContrast: (next: boolean) => void;
  setTtsAssist: (next: boolean) => void;
  announce: (msg: string, speakIfEnabled?: boolean) => void;
}

export const A11yContext = createContext<A11yState>({
  fontScale: 'normal',
  highContrast: false,
  ttsAssist: false,
  liveAnnouncement: '',
  setFontScale: () => {},
  setHighContrast: () => {},
  setTtsAssist: () => {},
  announce: () => {},
});

export function useA11y() {
  return useContext(A11yContext);
}

