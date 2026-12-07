/**
 * Soft-limit warnings: a toast when spending passes the warning share or the
 * limit, at most once a day for the same state (requirements TU-5).
 */
import type { BudgetStatus } from '#lib/ipc/usage.ts';
import { money } from './report.ts';

const KEY = 'kiln.budget.warned';
const DAY = 86_400_000;

/** What the warning is about; a new key warns again straight away. */
export function warnKey(s: BudgetStatus): string | null {
	if (!s.warn && !s.over) return null;
	const b = s.budget;
	return [s.over ? 'over' : 'warn', b.limitUsd, b.perProject, b.warnPct, s.projectId ?? ''].join('|');
}

export function warnText(s: BudgetStatus): string {
	const who = s.budget.perProject && s.projectName ? `${s.projectName} has used` : "You've used";
	const of = `${money(s.usedUsd)} of the ${money(s.budget.limitUsd)} soft limit in the last 30 days`;
	return s.over ? `${who} ${of}. Requests still run.` : `${who} ${of} (${s.budget.warnPct}% warning).`;
}

/** Whether to show the toast now; records it if so. */
export function shouldWarn(s: BudgetStatus | null, now = Date.now(), store: Pick<Storage, 'getItem' | 'setItem'> = localStorage): boolean {
	const key = s && warnKey(s);
	if (!key) return false;
	try {
		const last = JSON.parse(store.getItem(KEY) ?? 'null') as { key: string; at: number } | null;
		if (last && last.key === key && now - last.at < DAY) return false;
	} catch {
		/* a bad value just warns again */
	}
	store.setItem(KEY, JSON.stringify({ key, at: now }));
	return true;
}
