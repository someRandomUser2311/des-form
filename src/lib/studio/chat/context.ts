/** Context meter levels, labels and how compaction folds turns (CX-1, CX-4). */
import type { CompactionRow, ContextInfo, ContextParts } from '#lib/ipc/context.ts';
import { formatTokens, type Turn } from './transcript.ts';

/** Amber at 70%, red at 90%. */
export function meterLevel(percent: number): 'ok' | 'warn' | 'danger' {
	if (percent >= 90) return 'danger';
	if (percent >= 70) return 'warn';
	return 'ok';
}

export function percentLabel(percent: number): string {
	if (percent > 0 && percent < 1) return '<1%';
	return `${Math.round(percent)}%`;
}

export interface Part {
	key: keyof ContextParts;
	label: string;
	tokens: number;
	color: string;
}

/** The breakdown's rows (CX-2), biggest parts first after the system prompt; the reply reserve last. */
export function parts(info: ContextInfo): Part[] {
	const p = info.parts;
	const rows: Part[] = [
		{ key: 'system', label: 'System prompt & tools', tokens: p.system, color: 'var(--text-3)' },
		{ key: 'designSystem', label: info.designSystem ? `Design system (${info.designSystem})` : 'Design system', tokens: p.designSystem, color: '#b4532a' },
		{ key: 'files', label: 'Project files in context', tokens: p.files, color: 'var(--accent)' },
		{ key: 'history', label: info.compacted ? 'Summary + recent turns' : 'Chat history', tokens: p.history, color: 'var(--success)' },
		{ key: 'attachments', label: 'Attachments & selected elements', tokens: p.attachments, color: 'var(--warning)' }
	];
	return rows.filter((r) => r.tokens > 0 || r.key === 'history' || r.key === 'system');
}

export function compactionTitle(c: CompactionRow): string {
	return c.auto ? `Auto-compacted at ${c.threshold ?? 85}%` : 'Context compacted';
}

export function compactionRange(c: CompactionRow): string {
	return `${formatTokens(c.tokensBefore)} → ${formatTokens(c.tokensAfter)}`;
}

/**
 * Mark the turns a new compaction folded, like the backend does: the turns not
 * yet compacted, except the last `keptTurns`.
 */
export function foldTurns(turns: Turn[], c: CompactionRow): void {
	const open = turns.filter((t) => t.user && !t.user.compactedBy);
	for (const t of open.slice(0, Math.max(0, open.length - c.keptTurns))) {
		if (t.user) t.user = { ...t.user, compactedBy: c.id };
	}
}

/** Put a compaction's turns back. */
export function unfoldTurns(turns: Turn[], id: string): void {
	for (const t of turns) if (t.user?.compactedBy === id) t.user = { ...t.user, compactedBy: null };
}

/** Whether a turn is folded into a summary (shown dimmed, no longer sent). */
export function isFolded(t: Turn): boolean {
	return !!t.user?.compactedBy;
}

/** The compaction to show a divider after each turn: after the last turn it folded. */
export function dividers(turns: Turn[], compactions: CompactionRow[]): Map<string, CompactionRow> {
	const out = new Map<string, CompactionRow>();
	for (const c of compactions) {
		const last = turns.findLast((t) => t.user?.compactedBy === c.id);
		if (last) out.set(last.key, c);
	}
	return out;
}
