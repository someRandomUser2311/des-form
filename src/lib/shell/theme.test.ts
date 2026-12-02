import { describe, expect, it } from 'vitest';
import { parseThemeMode, resolveTheme } from './theme';

describe('theme', () => {
	it('parses stored values, defaulting to system', () => {
		expect(parseThemeMode('dark')).toBe('dark');
		expect(parseThemeMode('light')).toBe('light');
		expect(parseThemeMode(null)).toBe('system');
		expect(parseThemeMode('purple')).toBe('system');
	});

	it('resolves system mode from the OS preference', () => {
		expect(resolveTheme('system', true)).toBe('dark');
		expect(resolveTheme('system', false)).toBe('light');
		expect(resolveTheme('light', true)).toBe('light');
	});
});
