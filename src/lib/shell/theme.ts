export type ThemeMode = 'system' | 'light' | 'dark';
export type ResolvedTheme = 'light' | 'dark';

export const THEME_KEY = 'kiln-theme';

export function parseThemeMode(value: unknown): ThemeMode {
	return value === 'light' || value === 'dark' ? value : 'system';
}

export function resolveTheme(mode: ThemeMode, prefersDark: boolean): ResolvedTheme {
	if (mode === 'system') return prefersDark ? 'dark' : 'light';
	return mode;
}
