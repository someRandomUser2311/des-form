/** Library browsing: categories, tints, filters and craft totals. */
import type { CraftItem, Skill, Template } from '#lib/ipc/library.ts';

export const CATEGORIES = ['All', 'Prototype', 'Landing page', 'Dashboard', 'Slides', 'Mobile app', 'Email', 'Marketing'] as const;

/** Icon tile colours per category: [background, foreground]. */
const TINT: Record<string, [string, string]> = {
	Prototype: ['#e8ecff', '#3d5afe'],
	'Landing page': ['#fff0e6', '#ef6c1a'],
	Dashboard: ['#e0f5f9', '#0e7490'],
	Slides: ['#f3e8ff', '#7c3aed'],
	'Mobile app': ['#e3f4ea', '#198754'],
	Email: ['#fdf3dc', '#b7791f'],
	Marketing: ['#fde8ef', '#be185d']
};
export const tintOf = (category: string): [string, string] => TINT[category] ?? ['var(--surface-2)', 'var(--text-2)'];

type Item = Pick<Skill, 'name' | 'description' | 'category'> & { types?: string[] };

/** In the category (or one of its project types) and matching the search. */
export function matches(x: Item, category: string, q: string): boolean {
	const inCat = category === 'All' || x.category === category || (x.types ?? []).includes(category);
	const needle = q.trim().toLowerCase();
	return inCat && (!needle || `${x.name} ${x.description} ${x.category}`.toLowerCase().includes(needle));
}

export const filterSkills = (list: Skill[], category: string, q: string) => list.filter((s) => matches(s, category, q));
export const filterTemplates = (list: Template[], category: string, q: string) => list.filter((t) => matches(t, category, q));

/** Enabled guides and the tokens they add to every run. */
export function craftTotals(list: CraftItem[]): { on: number; tokens: number } {
	const on = list.filter((c) => c.enabled);
	return { on: on.length, tokens: on.reduce((n, c) => n + c.guide.tokens, 0) };
}

/** `3.4k` for 3400. */
export const kTokens = (n: number) => (n < 1000 ? String(n) : `${(n / 1000).toFixed(1)}k`);

/** 2.1 KB, 140 KB, 1.2 MB. */
export function fileSize(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`;
	return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** Files under a folder collapse to one row ("references/ · 3 files"). */
export function fileRows(files: { path: string; size: number }[]): { label: string; folder: boolean; detail: string }[] {
	const out: { label: string; folder: boolean; detail: string }[] = [];
	const dirs = new Map<string, number>();
	for (const f of files) {
		const i = f.path.indexOf('/');
		if (i < 0) out.push({ label: f.path, folder: false, detail: fileSize(f.size) });
		else dirs.set(f.path.slice(0, i + 1), (dirs.get(f.path.slice(0, i + 1)) ?? 0) + 1);
	}
	for (const [d, n] of dirs) out.push({ label: d, folder: true, detail: n === 1 ? '1 file' : `${n} files` });
	return out;
}
