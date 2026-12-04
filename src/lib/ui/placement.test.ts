import { describe, expect, it } from 'vitest';
import { place, splitTip } from './placement.ts';

const VW = 1000;
const VH = 800;

describe('place', () => {
	it('puts the box below and centred when there is room', () => {
		const p = place({ top: 100, left: 400, width: 40, height: 20 }, 100, 30, VW, VH);
		expect(p).toEqual({ top: 128, left: 370, side: 'bottom' });
	});

	it('flips to the opposite side near the edge', () => {
		const p = place({ top: 770, left: 400, width: 40, height: 20 }, 100, 30, VW, VH);
		expect(p.side).toBe('top');
		expect(p.top).toBe(770 - 8 - 30);
	});

	it('slides along the side to stay on screen', () => {
		const p = place({ top: 100, left: 0, width: 20, height: 20 }, 200, 30, VW, VH);
		expect(p.left).toBe(8);
		const q = place({ top: 100, left: 990, width: 10, height: 20 }, 200, 30, VW, VH);
		expect(q.left).toBe(VW - 8 - 200);
	});

	it('tries the other axis, then the roomiest side', () => {
		// A tall anchor that fills the height: neither top nor bottom fits.
		const p = place({ top: 0, left: 100, width: 200, height: VH }, 300, 100, VW, VH, 'bottom');
		expect(p.side).toBe('right');
		expect(p.left).toBe(308);
		// Fills everything: still placed, inside the viewport.
		const q = place({ top: 0, left: 0, width: VW, height: VH }, 300, 100, VW, VH, 'left');
		expect(q.left).toBeGreaterThanOrEqual(8);
		expect(q.top).toBeGreaterThanOrEqual(8);
	});

	it('honours a preferred side', () => {
		expect(place({ top: 300, left: 300, width: 50, height: 50 }, 120, 40, VW, VH, 'right').side).toBe('right');
		expect(place({ top: 300, left: 300, width: 50, height: 50 }, 120, 40, VW, VH, 'left')).toEqual({ top: 305, left: 172, side: 'left' });
	});
});

describe('splitTip', () => {
	it('splits a trailing shortcut', () => {
		expect(splitTip('Undo  ⌘Z')).toEqual({ text: 'Undo', kbd: '⌘Z' });
		expect(splitTip('Redo the edit  ⇧⌘Z')).toEqual({ text: 'Redo the edit', kbd: '⇧⌘Z' });
		expect(splitTip('Send ↵')).toEqual({ text: 'Send ↵', kbd: null });
		expect(splitTip(' Reload ')).toEqual({ text: 'Reload', kbd: null });
	});
});
