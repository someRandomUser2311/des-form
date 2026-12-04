import { describe, expect, it } from 'vitest';
import type { MessageRow } from '#lib/ipc/agent.ts';
import type { CompactionRow, ContextInfo } from '#lib/ipc/context.ts';
import { compactionRange, compactionTitle, dividers, foldTurns, isFolded, meterLevel, parts, percentLabel, unfoldTurns } from './context.ts';
import type { Turn } from './transcript.ts';

const user = (id: string): MessageRow => ({
	id,
	chatId: 'c',
	runId: `r-${id}`,
	seq: 0,
	role: 'user',
	text: id,
	reasoning: '',
	toolCallId: null,
	notice: null,
	model: null,
	agentRole: null,
	attachments: [],
	compactedBy: null,
	createdAt: 0
});
const turn = (id: string): Turn => ({ key: id, user: user(id), run: null, steps: [], live: null });

const compaction = (id: string, keptTurns: number, auto = false): CompactionRow => ({
	id,
	chatId: 'c',
	summary: '## Decisions made\n- one',
	tokensBefore: 96_400,
	tokensAfter: 9_100,
	auto,
	threshold: auto ? 85 : null,
	model: 'mini',
	messages: 4,
	keptTurns,
	createdAt: 0,
	undoneAt: null
});

describe('context meter', () => {
	it('turns amber at 70% and red at 90%', () => {
		expect(meterLevel(69.9)).toBe('ok');
		expect(meterLevel(70)).toBe('warn');
		expect(meterLevel(89.9)).toBe('warn');
		expect(meterLevel(90)).toBe('danger');
		expect(percentLabel(0.4)).toBe('<1%');
		expect(percentLabel(0)).toBe('0%');
		expect(percentLabel(38.4)).toBe('38%');
	});

	it('lists the breakdown parts', () => {
		const info = {
			designSystem: 'Editorial',
			compacted: false,
			parts: { system: 4200, designSystem: 2800, files: 0, history: 900, attachments: 0, reserve: 8192 }
		} as unknown as ContextInfo;
		expect(parts(info).map((p) => p.label)).toEqual(['System prompt & tools', 'Design system (Editorial)', 'Chat history']);
		const compacted = { ...info, compacted: true } as ContextInfo;
		expect(parts(compacted).at(-1)?.label).toBe('Summary + recent turns');
	});
});

describe('compaction', () => {
	it('labels the divider', () => {
		expect(compactionTitle(compaction('a', 4))).toBe('Context compacted');
		expect(compactionTitle(compaction('a', 4, true))).toBe('Auto-compacted at 85%');
		expect(compactionRange(compaction('a', 4))).toBe('96.4k → 9.1k');
	});

	it('folds all but the kept turns, and undoes', () => {
		const turns = ['t1', 't2', 't3', 't4'].map(turn);
		foldTurns(turns, compaction('a', 2));
		expect(turns.map(isFolded)).toEqual([true, true, false, false]);
		// A second compaction folds only turns still open.
		foldTurns(turns, compaction('b', 1));
		expect(turns.map((t) => t.user?.compactedBy)).toEqual(['a', 'a', 'b', null]);
		const d = dividers(turns, [compaction('a', 2), compaction('b', 1)]);
		expect([...d.entries()].map(([k, c]) => `${k}:${c.id}`)).toEqual(['t2:a', 't3:b']);
		unfoldTurns(turns, 'b');
		expect(turns.map(isFolded)).toEqual([true, true, false, false]);
	});
});
