import { describe, expect, it } from 'vitest';
import type { Revision } from '#lib/ipc/history.ts';
import { byDay, comparePair, dayLabel, fileChips, kindOf, matchesFilter, summaryOf, touchesMotion } from './history.ts';

const NOW = new Date(2026, 11, 4, 15, 0).getTime();
const rev = (seq: number, over: Partial<Revision> = {}): Revision => ({
	id: `r${seq}`,
	projectId: 'p',
	parentId: seq > 1 ? `r${seq - 1}` : null,
	seq,
	source: 'manual',
	label: `Edit ${seq}`,
	checkpoint: null,
	note: null,
	runId: null,
	filesAdded: 0,
	filesChanged: 1,
	filesRemoved: 0,
	paths: ['index.html'],
	createdAt: NOW - (10 - seq) * 3_600_000,
	...over
});

describe('history', () => {
	it('kinds, summaries and filters', () => {
		expect(kindOf(rev(1, { source: 'create' }))).toBe('start');
		expect(kindOf(rev(2, { source: 'agent' }))).toBe('agent');
		expect(kindOf(rev(3, { source: 'code' }))).toBe('manual');
		const cp = rev(4, { checkpoint: 'Client v1' });
		expect(kindOf(cp)).toBe('checkpoint');
		expect(summaryOf(cp)).toBe('Client v1');
		expect(matchesFilter(rev(3, { source: 'code' }), 'manual')).toBe(true);
		expect(matchesFilter(rev(2, { source: 'agent' }), 'manual')).toBe(false);
		expect(matchesFilter(cp, 'checkpoint')).toBe(true);
	});

	it('groups by day', () => {
		expect(dayLabel(NOW, NOW)).toBe('Today');
		expect(dayLabel(NOW - 86_400_000, NOW)).toBe('Yesterday');
		const g = byDay([rev(9), rev(8), rev(2, { createdAt: NOW - 86_400_000 })], NOW);
		expect(g.map((x) => [x.day, x.revs.length])).toEqual([
			['Today', 2],
			['Yesterday', 1]
		]);
	});

	it('picks the pair to compare, older first', () => {
		const revs = [rev(4), rev(3, { checkpoint: 'cp' }), rev(2), rev(1)];
		expect(comparePair(revs, 'r3', 'prev', 'r4')).toEqual({ before: revs[2], after: revs[1] });
		expect(comparePair(revs, 'r2', 'current', 'r4')).toEqual({ before: revs[2], after: revs[0] });
		expect(comparePair(revs, 'r4', 'checkpoint:r3', 'r4')).toEqual({ before: revs[1], after: revs[0] });
		expect(comparePair(revs, 'r1', 'prev', 'r4')).toEqual({ before: null, after: revs[3] });
		expect(comparePair(revs, 'r4', 'current', 'r4')).toEqual({ before: null, after: revs[0] });
		expect(comparePair(revs, 'nope', 'prev', 'r4')).toBeNull();
	});

	it('file chips and motion changes', () => {
		expect(fileChips(rev(1, { paths: ['a', 'b', 'c', 'd', 'e', 'f'] }))).toEqual({ shown: ['a', 'b', 'c', 'd'], more: 2 });
		expect(touchesMotion(['index.html', 'motion.json'])).toBe(true);
		expect(touchesMotion(['notmotion.css'])).toBe(false);
	});
});
