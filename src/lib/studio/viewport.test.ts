import { describe, expect, it } from 'vitest';
import { onlyStyles, parseLayout, parseWidth, stepZoom, viewportLabel, zoomLabel } from './viewport.ts';

describe('studio viewport', () => {
	it('parses custom widths within range', () => {
		expect(parseWidth('1024')).toBe(1024);
		expect(parseWidth(' 600px ')).toBe(600);
		expect(parseWidth('100')).toBeNull();
		expect(parseWidth('12.5')).toBeNull();
		expect(parseWidth('wide')).toBeNull();
	});

	it('steps through zoom levels', () => {
		expect(stepZoom(1, 1)).toBe(1.25);
		expect(stepZoom(1, -1)).toBe(0.75);
		expect(stepZoom(0.6, -1)).toBe(0.5);
		expect(stepZoom(0.5, -1)).toBe(0.5);
		expect(stepZoom(1.25, 1)).toBe(1.25);
	});

	it('labels', () => {
		expect(zoomLabel('fit', 0.634)).toBe('Fit · 63%');
		expect(zoomLabel(0.75, 0.75)).toBe('75%');
		expect(viewportLabel(390, 0)).toBe('390 × auto');
		expect(viewportLabel('fill', 911.4)).toBe('911 × auto');
	});

	it('validates stored layouts', () => {
		expect(parseLayout(null)).toEqual({ view: 'preview', viewport: 1280, zoom: 'fit', inspector: true });
		expect(parseLayout('{"view":"split","viewport":768,"zoom":0.5}')).toEqual({ view: 'split', viewport: 768, zoom: 0.5, inspector: true });
		expect(parseLayout('{"inspector":false}').inspector).toBe(false);
		expect(parseLayout('{"view":"x","viewport":-4,"zoom":9}')).toEqual({ view: 'preview', viewport: 1280, zoom: 'fit', inspector: true });
	});

	it('hot-swaps only pure CSS change sets', () => {
		expect(onlyStyles(['styles.css', 'tokens.css'])).toBe(true);
		expect(onlyStyles(['styles.css', 'index.html'])).toBe(false);
		expect(onlyStyles([])).toBe(false);
	});
});
