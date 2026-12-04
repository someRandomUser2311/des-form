import { describe, expect, it } from 'vitest';
import { parseFromBridge } from './protocol';

const rt = { tag: 'li', classes: ['item'], selector: 'ul.list > li:nth-of-type(2)', html: '<li class="item">Two</li>', anchorId: 'e7' };

describe('parseFromBridge', () => {
	it('accepts well-formed messages', () => {
		expect(parseFromBridge({ type: 'hover', id: 'e4', rect: { x: 1, y: 2, w: 3, h: 4 }, runtime: null })).not.toBeNull();
		expect(parseFromBridge({ type: 'hover', id: 'r2', rect: { x: 1, y: 2, w: 3, h: 4 }, runtime: { ...rt, html: '' } })).not.toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'r2', rect: null, shift: true, runtime: rt })).not.toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'e2', rect: null, shift: false, runtime: null, quote: 'Find it' })).not.toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'e2', rect: null, shift: false, runtime: null, quote: 'x'.repeat(501) })).toBeNull();
		expect(parseFromBridge({ type: 'textCommitted', id: 'e4', text: 'Hi' })).not.toBeNull();
		expect(parseFromBridge({ type: 'rects', rects: { e1: { x: 0, y: 0, w: 1, h: 1 }, r3: { x: 0, y: 0, w: 1, h: 1 } } })).not.toBeNull();
		expect(parseFromBridge({ type: 'stylesReloaded', matched: 1, ms: 12.5 })).not.toBeNull();
		expect(
			parseFromBridge({ type: 'inspected', id: 'e4', rect: { x: 0, y: 0, w: 10, h: 5 }, styles: { display: 'block', color: 'rgb(0, 0, 0)' }, text: 'Hi', childCount: 2 })
		).not.toBeNull();
		expect(parseFromBridge({ type: 'key', key: 'Enter', shift: true, meta: false, alt: false })).not.toBeNull();
		expect(parseFromBridge({ type: 'key', key: 'ArrowUp', shift: false, meta: false, alt: true })).not.toBeNull();
		expect(parseFromBridge({ type: 'key', key: 'Enter', shift: true, meta: false })).toBeNull();
	});

	it('rejects forged or malformed messages', () => {
		expect(parseFromBridge({ type: 'hover', id: '../x', rect: null, runtime: null })).toBeNull();
		expect(parseFromBridge({ type: 'textCommitted', id: 'e1', text: 'x'.repeat(30_000) })).toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'e1', rect: { x: 'a' }, shift: false, runtime: null })).toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'r1', rect: null, shift: false, runtime: { ...rt, tag: '<img onerror>' } })).toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'r1', rect: null, shift: false, runtime: { ...rt, anchorId: 'r1' } })).toBeNull();
		expect(parseFromBridge({ type: 'stylesReloaded', matched: -1, ms: 0 })).toBeNull();
		expect(parseFromBridge({ type: 'inspected', id: 'e1', rect: { x: 0, y: 0, w: 1, h: 1 }, styles: { onclick: 'x' }, text: '', childCount: 0 })).toBeNull();
		expect(parseFromBridge({ type: 'key', key: 'q', shift: false, meta: true, alt: false })).toBeNull();
		expect(parseFromBridge({ type: 'nope' })).toBeNull();
		expect(parseFromBridge('hover')).toBeNull();
	});
});
