/** Design-system browsing: filters, token groups and a scoped style for specimens. */
import type { DesignSystem } from '#lib/ipc/projects.ts';
import type { Token } from '#lib/ipc/library.ts';

export type DsFilter = 'all' | 'bundled' | 'mine' | 'light' | 'dark';
export type DsSort = 'name' | 'used';

export function filterSystems(list: DesignSystem[], f: DsFilter, q: string, sort: DsSort = 'name', used: Record<string, number> = {}): DesignSystem[] {
	const needle = q.trim().toLowerCase();
	const out = list.filter(
		(d) =>
			(f === 'all' || (f === 'bundled' && d.builtin) || (f === 'mine' && !d.builtin) || d.mode === f) &&
			(!needle || `${d.name} ${d.description}`.toLowerCase().includes(needle))
	);
	if (sort === 'used') out.sort((a, b) => (used[b.id] ?? 0) - (used[a.id] ?? 0) || a.name.localeCompare(b.name));
	return out;
}

export interface TokenGroups {
	colors: Token[];
	fonts: Token[];
	text: Token[];
	space: Token[];
	radius: Token[];
	shadow: Token[];
	other: Token[];
}

/** Tokens by what they are, in file order. */
export function groupTokens(tokens: Token[]): TokenGroups {
	const g: TokenGroups = { colors: [], fonts: [], text: [], space: [], radius: [], shadow: [], other: [] };
	for (const t of tokens) {
		const n = t.name;
		if (n.startsWith('--color-')) g.colors.push(t);
		else if (n.startsWith('--font-')) g.fonts.push(t);
		else if (n.startsWith('--text-')) g.text.push(t);
		else if (n.startsWith('--space-')) g.space.push(t);
		else if (n.startsWith('--radius-')) g.radius.push(t);
		else if (n.startsWith('--shadow-')) g.shadow.push(t);
		else g.other.push(t);
	}
	return g;
}

/**
 * The tokens as an inline style, so a specimen renders with them: only plain
 * custom-property names, and no values that could load anything.
 */
export function tokenStyle(tokens: Token[]): string {
	return tokens
		.filter((t) => /^--[a-zA-Z0-9_-]+$/.test(t.name) && !/url\(|expression\(|[;{}<>]/i.test(t.value))
		.map((t) => `${t.name}: ${t.value}`)
		.join('; ');
}

/** A value's pixels when it is a plain length (`12px`, `0.75rem`), for bars and boxes. */
export function px(value: string, rem = 16): number | null {
	const m = /^(-?[\d.]+)(px|rem|em)?$/.exec(value.trim());
	if (!m) return null;
	const n = parseFloat(m[1]);
	return m[2] === 'rem' || m[2] === 'em' ? n * rem : n;
}

/** `--color-accent-soft` → `accent-soft`. */
export const shortName = (name: string, prefix: string) => name.replace(prefix, '');

/** Headings of a Markdown guide, for the "On this page" list. */
export function outline(md: string): { level: number; text: string; slug: string }[] {
	const out: { level: number; text: string; slug: string }[] = [];
	let fence = false;
	for (const line of md.split('\n')) {
		if (line.startsWith('```')) fence = !fence;
		const m = !fence && /^(#{2,3})\s+(.+?)\s*#*$/.exec(line);
		if (m) out.push({ level: m[1].length, text: m[2], slug: slugOf(m[2]) });
	}
	return out;
}

export const slugOf = (s: string) =>
	s
		.toLowerCase()
		.replace(/[^a-z0-9]+/g, '-')
		.replace(/^-|-$/g, '');

/** As JSON: `{ "color-bg": "#fff", … }`. */
export const tokensJson = (tokens: Token[]) => JSON.stringify(Object.fromEntries(tokens.map((t) => [t.name.slice(2), t.value])), null, 2);
