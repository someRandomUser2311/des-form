import { describe, expect, it } from 'vitest';
import { parseFromBridge } from './protocol';

describe('parseFromBridge', () => {
	it('accepts well-formed messages', () => {
		expect(parseFromBridge({ type: 'hover', id: 'e4', rect: { x: 1, y: 2, w: 3, h: 4 }, runtimeTag: null })).not.toBeNull();
		expect(parseFromBridge({ type: 'textCommitted', id: 'e4', text: 'Hi' })).not.toBeNull();
		expect(parseFromBridge({ type: 'rects', rects: { e1: { x: 0, y: 0, w: 1, h: 1 } } })).not.toBeNull();
		expect(parseFromBridge({ type: 'stylesReloaded', matched: 1, ms: 12.5 })).not.toBeNull();
	});

	it('rejects forged or malformed messages', () => {
		expect(parseFromBridge({ type: 'hover', id: '../x', rect: null, runtimeTag: null })).toBeNull();
		expect(parseFromBridge({ type: 'textCommitted', id: 'e1', text: 'x'.repeat(30_000) })).toBeNull();
		expect(parseFromBridge({ type: 'click', id: 'e1', rect: { x: 'a' }, shift: false })).toBeNull();
		expect(parseFromBridge({ type: 'stylesReloaded', matched: -1, ms: 0 })).toBeNull();
		expect(parseFromBridge({ type: 'nope' })).toBeNull();
		expect(parseFromBridge('hover')).toBeNull();
	});
});
