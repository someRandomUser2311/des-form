/**
 * The page's element tree, from the backend's element map (source elements,
 * `e12`) plus elements the page's script created (`r3`, from the bridge).
 * Pure helpers: navigation, breadcrumbs, code line → element.
 */

import type { RuntimeInfo } from '#lib/bridge/protocol.ts';
import type { ElementInfo } from '#lib/ipc/preview.ts';

export interface Tree {
	byId: Map<string, ElementInfo>;
	/** Children in document order; `null` holds the top-level elements. */
	children: Map<string | null, string[]>;
	/** Document order, for sorting. */
	order: Map<string, number>;
}

export function buildTree(elements: ElementInfo[]): Tree {
	const byId = new Map<string, ElementInfo>();
	const children = new Map<string | null, string[]>();
	const order = new Map<string, number>();
	elements.forEach((e, i) => {
		byId.set(e.id, e);
		order.set(e.id, i);
	});
	for (const e of elements) {
		const p = e.parent && byId.has(e.parent) ? e.parent : null;
		const list = children.get(p);
		if (list) list.push(e.id);
		else children.set(p, [e.id]);
	}
	return { byId, children, order };
}

/** `h1.title`, `#hero`, `section.cards.grid` (two classes at most). */
export function shortName(el: { tag: string; htmlId?: string | null; classes: string[] }): string {
	const id = el.htmlId ? `#${el.htmlId}` : '';
	return `${el.tag}${id}${el.classes
		.slice(0, 2)
		.map((c) => `.${c}`)
		.join('')}`;
}

/** Parent of a source or runtime element. */
export function parentOf(t: Tree, runtime: Record<string, RuntimeInfo>, id: string): string | null {
	if (id.startsWith('r')) {
		const a = runtime[id]?.anchorId;
		return a && t.byId.has(a) ? a : null;
	}
	return t.byId.get(id)?.parent ?? null;
}

/** From the top-level element down to `id`. */
export function chainOf(t: Tree, runtime: Record<string, RuntimeInfo>, id: string): string[] {
	const out: string[] = [];
	const seen = new Set<string>();
	for (let cur: string | null = id; cur && !seen.has(cur); cur = parentOf(t, runtime, cur)) {
		seen.add(cur);
		out.unshift(cur);
	}
	return out;
}

export type Direction = 'parent' | 'child' | 'next' | 'prev';

/** The element to move to from `id`, or null when there's none that way. */
export function navigate(t: Tree, runtime: Record<string, RuntimeInfo>, id: string, dir: Direction): string | null {
	if (dir === 'parent') return parentOf(t, runtime, id);
	if (dir === 'child') return id.startsWith('r') ? null : (t.children.get(id)?.[0] ?? null);
	if (id.startsWith('r')) return null;
	const sibs = t.children.get(t.byId.get(id)?.parent ?? null) ?? [];
	const i = sibs.indexOf(id);
	if (i < 0) return null;
	return sibs[dir === 'next' ? i + 1 : i - 1] ?? null;
}

/** The innermost element whose source spans `line` (1-based). */
export function elementAtLine(t: Tree, line: number): ElementInfo | null {
	let best: ElementInfo | null = null;
	for (const e of t.byId.values()) {
		if (e.line > line || e.endLine < line) continue;
		// Deeper elements come later in document order, so ties go to the later one.
		if (!best || e.endLine - e.line <= best.endLine - best.line) best = e;
	}
	return best;
}

/** Layers rows: depth-first, skipping the children of collapsed elements. */
export function layerRows(t: Tree, collapsed: Set<string>): { id: string; depth: number; hasChildren: boolean }[] {
	const rows: { id: string; depth: number; hasChildren: boolean }[] = [];
	const walk = (parent: string | null, depth: number) => {
		for (const id of t.children.get(parent) ?? []) {
			const kids = t.children.get(id)?.length ?? 0;
			rows.push({ id, depth, hasChildren: kids > 0 });
			if (kids && !collapsed.has(id)) walk(id, depth + 1);
		}
	};
	walk(null, 0);
	return rows;
}

/** Expand the ancestors of `ids` so they show in Layers. */
export function expandTo(t: Tree, runtime: Record<string, RuntimeInfo>, collapsed: Set<string>, ids: string[]): Set<string> {
	const next = new Set(collapsed);
	for (const id of ids) for (const a of chainOf(t, runtime, id).slice(0, -1)) next.delete(a);
	return next;
}
