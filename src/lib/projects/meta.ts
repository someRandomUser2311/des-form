import { ChartColumn, MousePointerClick, PanelsTopLeft, Presentation, Smartphone } from '@lucide/svelte';
import type { Component } from 'svelte';
import type { DesignSystem, ProjectInfo, ProjectKind } from '#lib/ipc/projects.ts';

export interface KindMeta {
	kind: ProjectKind;
	label: string;
	short: string;
	/** What the type is for (tooltips). */
	tip: string;
	icon: Component;
}

export const KINDS: KindMeta[] = [
	{ kind: 'prototype', label: 'Prototype', short: 'Prototype', tip: 'A clickable multi-screen flow to try an idea', icon: MousePointerClick },
	{ kind: 'landing', label: 'Landing page', short: 'Landing', tip: 'A marketing page: hero, features, pricing, footer', icon: PanelsTopLeft },
	{ kind: 'dashboard', label: 'Dashboard', short: 'Dashboard', tip: 'Data-heavy screens with charts, tables and filters', icon: ChartColumn },
	{ kind: 'deck', label: 'Slide deck', short: 'Slides', tip: 'A presentation, one slide per section', icon: Presentation },
	{ kind: 'mobile', label: 'Mobile app', short: 'Mobile', tip: 'Phone-sized app screens', icon: Smartphone }
];

export const kindMeta = (k: ProjectKind): KindMeta => KINDS.find((m) => m.kind === k) ?? KINDS[0];

export type SortKey = 'edited' | 'name' | 'created';

/** Projects matching a search and type filter, sorted. */
export function filterProjects(
	list: ProjectInfo[],
	opts: { q?: string; kind?: ProjectKind | 'all'; sort?: SortKey },
	systems: DesignSystem[] = []
): ProjectInfo[] {
	const q = (opts.q ?? '').trim().toLowerCase();
	const dsName = (id: string | null) => systems.find((d) => d.id === id)?.name ?? '';
	const out = list.filter((i) => {
		const p = i.project;
		if (opts.kind && opts.kind !== 'all' && p.kind !== opts.kind) return false;
		if (!q) return true;
		return `${p.name} ${kindMeta(p.kind).label} ${dsName(p.designSystemId)} ${i.folder}`.toLowerCase().includes(q);
	});
	const sort = opts.sort ?? 'edited';
	out.sort((a, b) =>
		sort === 'name'
			? a.project.name.localeCompare(b.project.name)
			: sort === 'created'
				? b.project.createdAt - a.project.createdAt
				: b.project.updatedAt - a.project.updatedAt
	);
	return out;
}

/** Most recently opened (or edited) first. */
export function recentProjects(list: ProjectInfo[], n: number): ProjectInfo[] {
	const key = (i: ProjectInfo) => Math.max(i.project.openedAt ?? 0, i.project.updatedAt);
	return [...list].sort((a, b) => key(b) - key(a)).slice(0, n);
}

/** Example briefs on Home. */
export const EXAMPLES: { kind: ProjectKind; title: string; brief: string }[] = [
	{ kind: 'landing', title: 'Landing page', brief: 'Launch page for a calm budgeting app — hero, 3 benefits, testimonials, signup.' },
	{ kind: 'dashboard', title: 'Dashboard', brief: 'Support team dashboard: open tickets, response time trend, top issues table.' },
	{ kind: 'deck', title: 'Slide deck', brief: '8-slide quarterly update with metrics, wins, risks and next steps.' },
	{ kind: 'mobile', title: 'Mobile app', brief: 'Three onboarding screens for a plant-care app with progress dots.' },
	{ kind: 'prototype', title: 'Prototype', brief: 'Settings page with profile, notifications and a danger zone.' },
	{ kind: 'landing', title: 'Email', brief: 'Welcome email that matches our brand, with one clear call to action.' }
];

/** "fieldnote-landing" + ".html" for save dialogs. */
export function exportName(info: ProjectInfo, ext: string): string {
	const folder = info.folder.split('/').filter(Boolean).pop() ?? 'project';
	return `${folder}.${ext}`;
}

export function bytes(n: number): string {
	if (n < 1024) return `${n} B`;
	if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
	if (n < 1024 ** 3) return `${(n / 1024 / 1024).toFixed(1)} MB`;
	return `${(n / 1024 ** 3).toFixed(2)} GB`;
}
