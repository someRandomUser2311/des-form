import { describe, expect, it } from 'vitest';
import type { UsageEntry } from './report.ts';
import { applyFilters, groupBy, modelKey, niceStep, NO_FILTERS, options, perDay, short, startOfDay, toQuery, totals } from './report.ts';

const NOW = new Date(2026, 11, 7, 15, 0).getTime();
const DAY = 86_400_000;

function entry(o: Partial<UsageEntry['row']> & { project?: string; chat?: string }): UsageEntry {
	return {
		row: {
			id: Math.random(),
			at: NOW,
			projectId: o.project ? `p-${o.project}` : null,
			chatId: o.chat ? `c-${o.chat}` : null,
			messageId: null,
			runId: null,
			role: 'editor',
			purpose: 'agent',
			providerId: 'pv',
			providerName: 'Azure',
			model: 'gpt-mini',
			promptTokens: 1000,
			completionTokens: 200,
			cachedTokens: 400,
			reasoningTokens: null,
			estimated: false,
			ttftMs: 300,
			latencyMs: 2000,
			status: 'ok',
			httpStatus: 200,
			errorCode: null,
			retries: 0,
			costUsd: 0.01,
			...o
		},
		projectName: o.project ?? null,
		chatTitle: o.chat ?? null
	};
}

describe('usage report', () => {
	const log = [
		entry({ project: 'Site', chat: 'Hero' }),
		entry({ project: 'Site', chat: 'Hero', role: 'lead', model: 'big', costUsd: null, estimated: true, at: NOW - DAY }),
		entry({ project: 'Deck', chat: 'Outline', status: 'error', httpStatus: 401, promptTokens: null, completionTokens: null, cachedTokens: null, costUsd: null, at: NOW - 2 * DAY }),
		entry({ project: 'Deck', chat: 'Outline', retries: 1, purpose: 'compaction', role: 'utility', at: NOW - 40 * DAY })
	];

	it('filters by range, project, model and role', () => {
		expect(applyFilters(log, NO_FILTERS, NOW)).toHaveLength(3);
		expect(applyFilters(log, { ...NO_FILTERS, days: 90 }, NOW)).toHaveLength(4);
		expect(applyFilters(log, { ...NO_FILTERS, projectId: 'p-Site' }, NOW)).toHaveLength(2);
		expect(applyFilters(log, { ...NO_FILTERS, model: 'big · Azure' }, NOW)).toHaveLength(1);
		expect(applyFilters(log, { ...NO_FILTERS, role: 'lead' }, NOW)).toHaveLength(1);
		expect(toQuery({ ...NO_FILTERS, model: 'big · Azure' })).toMatchObject({ model: 'big', providerName: 'Azure', days: 30 });
	});

	it('totals split cached input and count errors, estimates and prices', () => {
		const t = totals(applyFilters(log, NO_FILTERS, NOW));
		expect(t).toMatchObject({ requests: 3, input: 1200, cached: 800, output: 400, estimated: 1, errors: 1, authFailures: 1, models: 2, pricedModels: 1 });
		expect(t.cost).toBeCloseTo(0.01);
		expect(t.medianTtft).toBe(300);
	});

	it('buckets tokens per local day, ending today', () => {
		const days = perDay(log, 7, NOW);
		expect(days).toHaveLength(7);
		expect(days[6].at).toBe(startOfDay(NOW));
		expect(days[6]).toMatchObject({ input: 600, cached: 400, output: 200, requests: 1 });
		expect(days[5].requests).toBe(1);
		expect(days[0].requests).toBe(0);
	});

	it('groups by model and project, biggest first', () => {
		const g = groupBy(log, modelKey, (e) => [e.row.model, e.row.providerName]);
		expect(g[0]).toMatchObject({ key: 'gpt-mini · Azure', requests: 3, priced: true, compactions: 1 });
		expect(g[1]).toMatchObject({ label: 'big', priced: false, estimated: true });
		const o = options(log, 'p-Deck');
		expect(o.projects.map((p) => p.name)).toEqual(['Deck', 'Site']);
		expect(o.chats).toEqual([{ id: 'c-Outline', name: 'Outline' }]);
	});

	it('formats axis steps and short numbers', () => {
		expect(niceStep(9000)).toBe(2000);
		expect(niceStep(10_000)).toBe(2500);
		expect(niceStep(0)).toBe(1);
		expect(short(1234)).toBe('1.2k');
		expect(short(2_500_000)).toBe('2.5M');
	});
});
