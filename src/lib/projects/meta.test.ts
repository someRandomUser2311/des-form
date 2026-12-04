import { describe, expect, it } from 'vitest';
import type { ProjectInfo } from '#lib/ipc/projects.ts';
import { bytes, exportName, filterProjects, kindMeta, recentProjects } from './meta.ts';

function info(name: string, over: Partial<ProjectInfo['project']> = {}): ProjectInfo {
	return {
		missing: false,
		folder: `~/Documents/Kiln Projects/${name.toLowerCase().replace(/\s+/g, '-')}`,
		project: {
			id: name,
			name,
			kind: 'prototype',
			designSystemId: 'editorial',
			modelId: null,
			root: '/x',
			entry: 'index.html',
			brief: null,
			headRevisionId: null,
			createdAt: 0,
			updatedAt: 0,
			openedAt: null,
			trashedAt: null,
			skillId: null,
			dsDraft: null,
			...over
		}
	};
}

const ds = [
	{ id: 'editorial', name: 'Editorial' },
	{ id: 'mono', name: 'Mono' }
] as Parameters<typeof filterProjects>[2];

describe('projects list', () => {
	const list = [
		info('Fieldnote landing', { kind: 'landing', updatedAt: 30, createdAt: 1 }),
		info('Ops dashboard', { kind: 'dashboard', designSystemId: 'mono', updatedAt: 20, createdAt: 3 }),
		info('Board deck', { kind: 'deck', updatedAt: 10, createdAt: 2, openedAt: 50 })
	];

	it('sorts by edit time, name or creation', () => {
		expect(filterProjects(list, {}).map((i) => i.project.name)).toEqual(['Fieldnote landing', 'Ops dashboard', 'Board deck']);
		expect(filterProjects(list, { sort: 'name' }).map((i) => i.project.name)).toEqual(['Board deck', 'Fieldnote landing', 'Ops dashboard']);
		expect(filterProjects(list, { sort: 'created' }).map((i) => i.project.name)).toEqual(['Ops dashboard', 'Board deck', 'Fieldnote landing']);
	});

	it('filters by type and searches name, type and design system', () => {
		expect(filterProjects(list, { kind: 'deck' }).map((i) => i.project.name)).toEqual(['Board deck']);
		expect(filterProjects(list, { q: 'mono' }, ds).map((i) => i.project.name)).toEqual(['Ops dashboard']);
		expect(filterProjects(list, { q: 'landing page' }, ds).map((i) => i.project.name)).toEqual(['Fieldnote landing']);
		expect(filterProjects(list, { q: 'nothing' })).toEqual([]);
	});

	it('recent uses the later of opened and edited', () => {
		expect(recentProjects(list, 2).map((i) => i.project.name)).toEqual(['Board deck', 'Fieldnote landing']);
	});

	it('formats helpers', () => {
		expect(kindMeta('deck').label).toBe('Slide deck');
		expect(exportName(list[0], 'zip')).toBe('fieldnote-landing.zip');
		expect(bytes(512)).toBe('512 B');
		expect(bytes(2048)).toBe('2.0 KB');
		expect(bytes(3 * 1024 * 1024)).toBe('3.0 MB');
	});
});
