import { describe, expect, it } from 'vitest';
import type { RuntimeInfo } from '#lib/bridge/protocol.ts';
import type { ElementInfo } from '#lib/ipc/preview.ts';
import { buildTree, chainOf, elementAtLine, expandTo, layerRows, navigate, shortName } from './tree.ts';

const el = (id: string, tag: string, parent: string | null, line: number, endLine: number, classes: string[] = []): ElementInfo => ({
	id,
	tag,
	htmlId: null,
	classes,
	line,
	col: 1,
	endLine,
	parent,
	textEditable: false,
	confident: true
});

// body(1–20) > header(2–5) > h1(3), nav(4)
//            > main(6–19) > section.cards(7–18) > article(8–10), article(11–13)
const ELEMENTS = [
	el('e1', 'body', null, 1, 20),
	el('e2', 'header', 'e1', 2, 5),
	el('e3', 'h1', 'e2', 3, 3, ['title']),
	el('e4', 'nav', 'e2', 4, 4),
	el('e5', 'main', 'e1', 6, 19),
	el('e6', 'section', 'e5', 7, 18, ['cards', 'grid', 'wide']),
	el('e7', 'article', 'e6', 8, 10),
	el('e8', 'article', 'e6', 11, 13)
];
const RT: Record<string, RuntimeInfo> = {
	r1: { tag: 'div', classes: ['toast'], selector: 'main > div.toast', html: '', anchorId: 'e5' }
};

describe('element tree', () => {
	const t = buildTree(ELEMENTS);

	it('names elements', () => {
		expect(shortName(ELEMENTS[5])).toBe('section.cards.grid');
		expect(shortName({ tag: 'div', htmlId: 'hero', classes: [] })).toBe('div#hero');
	});

	it('builds breadcrumbs, runtime elements under their anchor', () => {
		expect(chainOf(t, RT, 'e7')).toEqual(['e1', 'e5', 'e6', 'e7']);
		expect(chainOf(t, RT, 'r1')).toEqual(['e1', 'e5', 'r1']);
	});

	it('moves to parent, first child and siblings', () => {
		expect(navigate(t, RT, 'e3', 'parent')).toBe('e2');
		expect(navigate(t, RT, 'e2', 'child')).toBe('e3');
		expect(navigate(t, RT, 'e3', 'next')).toBe('e4');
		expect(navigate(t, RT, 'e4', 'next')).toBeNull();
		expect(navigate(t, RT, 'e8', 'prev')).toBe('e7');
		expect(navigate(t, RT, 'e1', 'parent')).toBeNull();
		expect(navigate(t, RT, 'e3', 'child')).toBeNull();
		expect(navigate(t, RT, 'r1', 'parent')).toBe('e5');
		expect(navigate(t, RT, 'r1', 'next')).toBeNull();
	});

	it('finds the innermost element on a code line', () => {
		expect(elementAtLine(t, 3)?.id).toBe('e3');
		expect(elementAtLine(t, 9)?.id).toBe('e7');
		expect(elementAtLine(t, 14)?.id).toBe('e6');
		expect(elementAtLine(t, 19)?.id).toBe('e5');
		expect(elementAtLine(t, 40)).toBeNull();
	});

	it('lists layers, collapsing and expanding to a selection', () => {
		expect(layerRows(t, new Set()).map((r) => `${r.depth}:${r.id}`)).toEqual(['0:e1', '1:e2', '2:e3', '2:e4', '1:e5', '2:e6', '3:e7', '3:e8']);
		const collapsed = new Set(['e2', 'e6']);
		expect(layerRows(t, collapsed).map((r) => r.id)).toEqual(['e1', 'e2', 'e5', 'e6']);
		expect([...expandTo(t, RT, collapsed, ['e7'])]).toEqual(['e2']);
	});
});
