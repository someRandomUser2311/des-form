import { describe, expect, it } from 'vitest';
import { elementLabel, fileFromPath } from './label';

describe('elementLabel', () => {
	it('matches the inspector format', () => {
		const el = { tag: 'h1', htmlId: null, classes: ['title'], line: 14 };
		expect(elementLabel(el, { x: 0, y: 0, w: 320.4, h: 47.6 }, 'index.html')).toBe('h1.title 320×48 · index.html:14');
	});

	it('includes the id and at most two classes', () => {
		const el = { tag: 'section', htmlId: 'pricing', classes: ['a', 'b', 'c'], line: 3 };
		expect(elementLabel(el, null, 'p.html')).toBe('section#pricing.a.b · p.html:3');
	});
});

describe('fileFromPath', () => {
	it('maps preview paths to project files', () => {
		expect(fileFromPath('/p/abc/index.html', 'abc')).toBe('index.html');
		expect(fileFromPath('/p/abc/', 'abc')).toBe('index.html');
		expect(fileFromPath('/p/abc/docs/My%20Page.html', 'abc')).toBe('docs/My Page.html');
		expect(fileFromPath('/p/other/index.html', 'abc')).toBeNull();
		expect(fileFromPath('/p/abc/~t/docs/a.html', 'abc')).toBe('docs/a.html');
		expect(fileFromPath('/p/abc/~t/', 'abc')).toBe('index.html');
	});
});
