import { parseThemeMode, resolveTheme, THEME_KEY, type ThemeMode } from './theme';

/** App theme. "system" follows macOS; light/dark pin it. Persisted per machine. */
class ThemeStore {
	mode = $state<ThemeMode>('system');

	init() {
		try {
			this.mode = parseThemeMode(localStorage.getItem(THEME_KEY));
		} catch {
			this.mode = 'system';
		}
		this.apply();
	}

	set(mode: ThemeMode) {
		this.mode = mode;
		try {
			if (mode === 'system') localStorage.removeItem(THEME_KEY);
			else localStorage.setItem(THEME_KEY, mode);
		} catch {
			// storage unavailable: the choice still applies for this session
		}
		this.apply();
	}

	/** Cycle system → light → dark, used by the sidebar shortcut. */
	toggle() {
		const prefersDark = matchMedia('(prefers-color-scheme: dark)').matches;
		this.set(resolveTheme(this.mode, prefersDark) === 'dark' ? 'light' : 'dark');
	}

	private apply() {
		const root = document.documentElement;
		if (this.mode === 'system') delete root.dataset.theme;
		else root.dataset.theme = this.mode;
	}
}

export const theme = new ThemeStore();
