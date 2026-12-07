import { describe, expect, it } from 'vitest';
import type { BudgetStatus } from '#lib/ipc/usage.ts';
import { shouldWarn, warnText } from './budget.ts';

const mem = () => {
	const m = new Map<string, string>();
	return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
};
const status = (used: number, over = false): BudgetStatus => ({
	budget: { limitUsd: 40, perProject: false, warnPct: 80 },
	usedUsd: used,
	projectId: null,
	projectName: null,
	warn: used >= 32,
	over
});

describe('budget warnings', () => {
	it('warns once a day per state, again when the limit is passed', () => {
		const s = mem();
		expect(shouldWarn(status(10), 0, s)).toBe(false);
		expect(shouldWarn(status(33), 0, s)).toBe(true);
		expect(shouldWarn(status(34), 1000, s)).toBe(false);
		expect(shouldWarn(status(41, true), 2000, s)).toBe(true);
		expect(shouldWarn(status(41, true), 86_400_000 + 2001, s)).toBe(true);
		expect(shouldWarn(null, 0, s)).toBe(false);
	});
	it('says how much was used', () => {
		expect(warnText(status(33))).toBe("You've used $33.00 of the $40.00 soft limit in the last 30 days (80% warning).");
		expect(warnText({ ...status(41, true), budget: { limitUsd: 40, perProject: true, warnPct: 80 }, projectName: 'Deck' })).toContain('Deck has used $41.00');
	});
});
