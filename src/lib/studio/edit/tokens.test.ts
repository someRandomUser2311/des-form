import { describe, expect, it } from 'vitest';
import { colorHex, matchToken, normalizeValue, parseTokens, snapToken, toPx } from './tokens.ts';

const CSS = `/* Editorial */
:root {
	--color-text: #1f1b16;
	--color-accent: #b4532a;
	--color-link: var(--color-accent);
	--font-display: "Iowan Old Style", Georgia, serif;
	--font-body: -apple-system, system-ui, sans-serif;
	--display-weight: 400;
	--text-sm: 0.875rem;
	--text-base: 1rem;
	--leading-body: 1.6;
	--space-2: 8px;
	--space-4: 16px;
	--space-5: 24px;
	--radius-sm: 6px;
	--shadow-sm: 0 1px 2px rgb(31 27 22 / 0.06);
}`;

describe('design tokens', () => {
	const tokens = parseTokens(CSS);
	const kind = (n: string) => tokens.find((t) => t.name === n)?.kind;

	it('reads and classifies tokens', () => {
		expect(tokens).toHaveLength(14);
		expect([kind('color-text'), kind('color-link'), kind('font-display'), kind('display-weight'), kind('text-sm'), kind('leading-body'), kind('space-4'), kind('radius-sm'), kind('shadow-sm')]).toEqual([
			'color',
			'color',
			'font',
			'weight',
			'size',
			'leading',
			'space',
			'radius',
			'shadow'
		]);
		expect(tokens.find((t) => t.name === 'color-link')?.resolved).toBe('#b4532a');
	});

	it('normalises colours and lengths', () => {
		expect(colorHex('rgb(31, 27, 22)')).toBe('#1f1b16');
		expect(colorHex('rgb(31 27 22 / 1)')).toBe('#1f1b16');
		expect(colorHex('rgba(0, 0, 0, 0)')).toBeNull();
		expect(colorHex('#FFF')).toBe('#ffffff');
		expect(toPx('0.875rem')).toBe(14);
		expect(toPx('0')).toBe(0);
		expect(toPx('50%')).toBeNull();
	});

	it('matches computed values to tokens', () => {
		expect(matchToken(tokens, 'color', 'rgb(180, 83, 42)')?.name).toBe('color-accent');
		expect(matchToken(tokens, 'color', 'rgb(1, 2, 3)')).toBeNull();
		expect(matchToken(tokens, 'padding-top', '16px')?.name).toBe('space-4');
		expect(matchToken(tokens, 'font-size', '14px')?.name).toBe('text-sm');
		expect(matchToken(tokens, 'font-family', '"Iowan Old Style", serif')?.name).toBe('font-display');
		expect(matchToken(tokens, 'margin-top', 'var(--space-5)')?.name).toBe('space-5');
		// No tokens of the kind: nothing to match (and nothing to flag).
		expect(matchToken(tokens, 'border-top-width', '1px')).toBeNull();
	});

	it('snaps typed values to nearby tokens', () => {
		expect(snapToken(tokens, 'padding-left', '15px')?.name).toBe('space-4');
		expect(snapToken(tokens, 'padding-left', '20px')).toBeNull();
		expect(snapToken(tokens, 'border-radius', '7px')?.name).toBe('radius-sm');
		expect(snapToken(tokens, 'margin-top', '0')).toBeNull();
		expect(normalizeValue('padding-top', '12')).toBe('12px');
		expect(normalizeValue('line-height', '1.4')).toBe('1.4');
		expect(normalizeValue('color', '--color-text')).toBe('var(--color-text)');
	});
});
