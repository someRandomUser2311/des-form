/** History page helpers: revision kinds, day groups, filters and which two revisions to compare. */
import type { Revision } from '#lib/ipc/history.ts';

export type RevKind = 'agent' | 'manual' | 'checkpoint' | 'restore' | 'start' | 'external';
export type RevFilter = 'all' | 'agent' | 'manual' | 'checkpoint';
/** What the selected revision is compared with. */
export type CompareBase = 'prev' | 'current' | `checkpoint:${string}`;

export function kindOf(r: Revision): RevKind {
	if (r.checkpoint) return 'checkpoint';
	switch (r.source) {
		case 'agent':
			return 'agent';
		case 'manual':
		case 'code':
			return 'manual';
		case 'restore':
			return 'restore';
		case 'external':
			return 'external';
		default:
			return 'start';
	}
}

export const KIND_LABEL: Record<RevKind, string> = {
	agent: 'Agent edit',
	manual: 'Manual edit',
	checkpoint: 'Checkpoint',
	restore: 'Restore',
	start: 'Created',
	external: 'Outside edit'
};

/** The line shown for a revision: a checkpoint's name, else its label. */
export function summaryOf(r: Revision): string {
	if (r.checkpoint) return r.checkpoint;
	if (r.label) return r.label;
	return KIND_LABEL[kindOf(r)];
}

export function matchesFilter(r: Revision, f: RevFilter): boolean {
	if (f === 'all') return true;
	const k = kindOf(r);
	if (f === 'checkpoint') return k === 'checkpoint';
	if (f === 'agent') return r.source === 'agent';
	return r.source === 'manual' || r.source === 'code';
}

const sameDay = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

export function dayLabel(ts: number, now = Date.now()): string {
	const d = new Date(ts);
	const today = new Date(now);
	if (sameDay(d, today)) return 'Today';
	const y = new Date(now);
	y.setDate(y.getDate() - 1);
	if (sameDay(d, y)) return 'Yesterday';
	return d.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short', year: d.getFullYear() === today.getFullYear() ? undefined : 'numeric' });
}

export function timeLabel(ts: number): string {
	return new Date(ts).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}

/** Revisions (newest first) grouped by day, keeping order. */
export function byDay(revs: Revision[], now = Date.now()): { day: string; revs: Revision[] }[] {
	const out: { day: string; revs: Revision[] }[] = [];
	for (const r of revs) {
		const day = dayLabel(r.createdAt, now);
		const last = out.at(-1);
		if (last && last.day === day) last.revs.push(r);
		else out.push({ day, revs: [r] });
	}
	return out;
}

/**
 * The two revisions to compare, older first. `revs` is newest first and
 * `current` is the revision the folder is at. `before` is null when there is
 * nothing to compare with (the first revision, or the same one twice).
 */
export function comparePair(
	revs: Revision[],
	selId: string,
	base: CompareBase,
	current: string | null
): { before: Revision | null; after: Revision } | null {
	const sel = revs.find((r) => r.id === selId);
	if (!sel) return null;
	let other: Revision | null;
	if (base === 'prev') {
		other = (sel.parentId && revs.find((r) => r.id === sel.parentId)) || null;
	} else if (base === 'current') {
		other = revs.find((r) => r.id === current) ?? revs[0] ?? null;
	} else {
		const id = base.slice('checkpoint:'.length);
		other = revs.find((r) => r.id === id) ?? null;
	}
	if (!other || other.id === sel.id) return { before: null, after: sel };
	return other.seq < sel.seq ? { before: other, after: sel } : { before: sel, after: other };
}

/** Changed files as chips: path and a +/−/~ mark, at most `max`. */
export function fileChips(r: Revision, max = 4): { shown: string[]; more: number } {
	return { shown: r.paths.slice(0, max), more: Math.max(0, r.paths.length - max) };
}

/** Motion files changed between two revisions: the replay is worth offering. */
export const touchesMotion = (paths: string[]) => paths.some((p) => /(^|\/)motion\.(json|css|js)$/.test(p));
