import { describe, expect, it } from 'vitest';
import type { MessageRow, RunRow, ToolCallRow } from '#lib/ipc/agent.ts';
import { applyEvent, buildTurns, displayText, formatTokens, groupSteps, toolVerb } from './transcript.ts';

const msg = (id: string, seq: number, role: MessageRow['role'], text: string, runId = 'r1'): MessageRow => ({
	id,
	chatId: 'c',
	runId,
	seq,
	role,
	text,
	reasoning: '',
	toolCallId: null,
	notice: null,
	model: null,
	agentRole: role === 'assistant' ? 'lead' : null,
	attachments: [],
	compactedBy: null,
	createdAt: 0
});

const run = (status: RunRow['status'] = 'done'): RunRow => ({
	id: 'r1',
	projectId: 'p',
	chatId: 'c',
	status,
	modelId: 'm',
	modelName: 'mock-agent',
	providerName: 'Mock',
	steps: 2,
	promptTokens: 100,
	completionTokens: 20,
	baseRevisionId: 'a',
	revisionId: 'b',
	error: null,
	limitReason: null,
	role: 'lead',
	routeReason: 'open-ended request',
	escalation: null,
	overwrite: [],
	startedAt: 0,
	endedAt: 1
});

const tool = (id: string, messageId: string, status: ToolCallRow['status'] = 'ok'): ToolCallRow => ({
	id,
	runId: 'r1',
	messageId,
	callId: id,
	name: 'write_file',
	args: '{}',
	status,
	summary: 'Created index.html',
	path: 'index.html',
	added: 10,
	removed: 0,
	ms: 1,
	createdAt: 0
});

describe('transcript', () => {
	it('groups saved rows into turns', () => {
		const turns = buildTurns({
			chat: { id: 'c', projectId: 'p', title: 'Chat', createdAt: 0, updatedAt: 0 },
			messages: [msg('u', 1, 'user', 'Build it'), msg('a1', 2, 'assistant', ''), msg('a2', 4, 'assistant', 'Done')],
			toolCalls: [tool('t1', 'a1')],
			runs: [run()],
			model: null,
			compactions: []
		});
		expect(turns).toHaveLength(1);
		expect(turns[0].steps.map((s) => s.tools.length)).toEqual([1, 0]);
		expect(turns[0].run?.status).toBe('done');
	});

	it('applies live events', () => {
		const turns: ReturnType<typeof buildTurns> = [];
		applyEvent(turns, { type: 'runStarted', run: run('running'), message: msg('u', 1, 'user', 'Build it') });
		applyEvent(turns, { type: 'agent', event: { type: 'stepStarted', step: 1 } });
		applyEvent(turns, { type: 'agent', event: { type: 'reasoningDelta', text: 'Hmm' } }, 1000);
		applyEvent(turns, { type: 'agent', event: { type: 'textDelta', text: 'On it' } }, 2500);
		applyEvent(turns, { type: 'agent', event: { type: 'toolPending', index: 0, name: 'write_file', path: null } });
		applyEvent(turns, { type: 'agent', event: { type: 'toolPending', index: 0, name: 'write_file', path: 'index.html' } });
		const live = turns[0].live!;
		expect(live.reasoningMs).toBe(1500);
		expect(live.pending).toEqual([{ index: 0, name: 'write_file', path: 'index.html' }]);
		applyEvent(turns, { type: 'message', message: msg('a1', 2, 'assistant', 'On it') });
		expect(turns[0].live!.text).toBe('');
		applyEvent(turns, { type: 'tool', tool: tool('t1', 'a1', 'running') });
		applyEvent(turns, { type: 'tool', tool: tool('t1', 'a1') });
		expect(turns[0].steps[0].tools).toHaveLength(1);
		expect(turns[0].steps[0].tools[0].status).toBe('ok');
		applyEvent(turns, { type: 'runFinished', run: run(), history: null });
		expect(turns[0].live).toBeNull();
		expect(turns[0].run?.status).toBe('done');
	});

	it('hides artifact blocks', () => {
		expect(displayText('Here.\n<artifact path="a.html">\n<p>x</p>\n</artifact>\nDone.')).toBe('Here.\n\nDone.');
		expect(displayText('Here.\n<artifact path="a.html">\n<p>x')).toBe('Here.');
	});

	it('formats', () => {
		expect(toolVerb({ name: 'write_file', status: 'ok', summary: 'Created a' })).toBe('Created');
		expect(toolVerb({ name: 'edit_file', status: 'ok', summary: '' }, true)).toBe('Editing');
		expect(toolVerb({ name: 'write_motion', status: 'ok', summary: 'Wrote motion.json · 1 track' })).toBe('Wrote animations');
		expect(toolVerb({ name: 'read_motion', status: 'ok', summary: '' }, true)).toBe('Reading animations');
		expect(toolVerb({ name: 'edit_file', status: 'error', summary: 'Couldn’t edit a' })).toBe('Couldn’t edit a');
		expect(formatTokens(950)).toBe('950');
		expect(formatTokens(28_600)).toBe('28.6k');
		expect(formatTokens(412_000)).toBe('412k');
	});

	it('tracks phases and groups steps by role', () => {
		const turns = buildTurns({
			chat: { id: 'c', projectId: 'p', title: 'Chat', createdAt: 0, updatedAt: 0 },
			messages: [],
			toolCalls: [],
			runs: [],
			model: null,
			compactions: []
		});
		applyEvent(turns, { type: 'runStarted', run: run('running'), message: msg('u', 1, 'user', 'like this') });
		applyEvent(turns, { type: 'phase', role: 'vision', model: 'eyes', provider: 'P', step: 'vision' });
		expect(turns[0].live?.phase?.role).toBe('vision');
		applyEvent(turns, { type: 'phase', role: 'editor', model: 'mini', provider: 'P', step: 'act' });
		expect(turns[0].run?.role).toBe('editor');
		expect(turns[0].run?.modelName).toBe('mini');

		const v = { ...msg('v', 2, 'assistant', 'A table'), agentRole: 'vision' as const, model: 'eyes' };
		const e1 = { ...msg('e1', 3, 'assistant', ''), agentRole: 'editor' as const, model: 'mini' };
		const e2 = { ...msg('e2', 4, 'assistant', 'Done'), agentRole: 'editor' as const, model: 'mini' };
		const groups = groupSteps([v, e1, e2].map((message) => ({ message, tools: [] })));
		expect(groups.map((g) => [g.role, g.steps.length])).toEqual([
			['vision', 1],
			['editor', 2]
		]);
	});
});
