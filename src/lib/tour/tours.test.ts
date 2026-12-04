import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { MAIN_NAV } from '#lib/shell/nav.ts';
import { onRoute, parseSeen, TOURS } from './tours.ts';

function svelteFiles(dir: string): string[] {
	return readdirSync(dir).flatMap((f) => {
		const p = join(dir, f);
		return statSync(p).isDirectory() ? svelteFiles(p) : p.endsWith('.svelte') ? [p] : [];
	});
}

describe('tours', () => {
	it('point at elements that exist in the markup', () => {
		const markup = svelteFiles('src').map((f) => readFileSync(f, 'utf8')).join('\n');
		const nav = new Set(['nav.settings', 'nav.help', 'nav.roles', ...MAIN_NAV.map((n) => `nav.${n.key}`)]);
		for (const tour of Object.values(TOURS)) {
			for (const step of tour.steps) {
				if (!step.target) continue;
				const found = markup.includes(`data-tour="${step.target}"`) || (nav.has(step.target) && markup.includes('data-tour="nav.{item.key}"'));
				expect(found, `${tour.id}: ${step.target}`).toBe(true);
			}
			expect(tour.steps[0].target, `${tour.id} opens with a welcome card`).toBeUndefined();
		}
	});

	it('reads what was seen, ignoring junk', () => {
		expect(parseSeen(null)).toEqual([]);
		expect(parseSeen('nope')).toEqual([]);
		expect(parseSeen('{"seen":["app","x",3]}')).toEqual(['app']);
		expect(parseSeen('{"seen":["studio","app"]}')).toEqual(['studio', 'app']);
	});

	it('knows its route', () => {
		expect(onRoute(TOURS.app, '/')).toBe(true);
		expect(onRoute(TOURS.app, '/projects')).toBe(false);
		expect(onRoute(TOURS.studio, '/studio/abc')).toBe(true);
		expect(onRoute(TOURS.studio, '/')).toBe(false);
	});
});
