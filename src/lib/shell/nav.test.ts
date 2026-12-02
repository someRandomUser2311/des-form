import { describe, expect, it } from 'vitest';
import { activeNav, isFullBleed } from './nav';

describe('nav', () => {
	it('marks the active item', () => {
		expect(activeNav('/')).toBe('home');
		expect(activeNav('/projects')).toBe('projects');
		expect(activeNav('/settings/providers')).toBe('settings');
		expect(activeNav('/design-systems/editorial')).toBe('design-systems');
		expect(activeNav('/studio/abc')).toBeNull();
	});

	it('hides the sidebar for studio and onboarding', () => {
		expect(isFullBleed('/studio/abc')).toBe(true);
		expect(isFullBleed('/onboarding')).toBe(true);
		expect(isFullBleed('/projects')).toBe(false);
	});
});
