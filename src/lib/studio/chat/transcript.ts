/**
 * The chat as turns: a user message, the run it started, and the run's steps
 * (assistant messages with their tool calls). Built from saved rows, then kept
 * up to date by live `ChatEvent`s.
 */
import type { ChatEvent, MessageRow, RunRow, ToolCallRow, Transcript } from '#lib/ipc/agent.ts';
import type { AgentRole } from '#lib/ipc/bindings.ts';

export interface Phase {
	role: AgentRole;
	model: string;
	/** "vision", "plan" or "act". */
	step: string;
}

export interface Pending {
	index: number;
	name: string;
	path: string | null;
}

export interface Live {
	step: number;
	text: string;
	reasoning: string;
	pending: Pending[];
	retry: { attempt: number; delayMs: number; reason: string } | null;
	promptTokens: number;
	completionTokens: number;
	/** When the run started streaming (ms), for "Thought for …". */
	reasoningStarted: number | null;
	reasoningMs: number;
	/** The phase streaming now (Vision, the Design lead's plan, the acting role). */
	phase: Phase | null;
}

export interface Step {
	message: MessageRow;
	tools: ToolCallRow[];
}

export interface Turn {
	key: string;
	user: MessageRow | null;
	run: RunRow | null;
	steps: Step[];
	live: Live | null;
}

export function emptyLive(): Live {
	return {
		step: 0,
		text: '',
		reasoning: '',
		pending: [],
		retry: null,
		promptTokens: 0,
		completionTokens: 0,
		reasoningStarted: null,
		reasoningMs: 0,
		phase: null
	};
}

export function buildTurns(t: Transcript): Turn[] {
	const runs = new Map(t.runs.map((r) => [r.id, r]));
	const tools = new Map<string, ToolCallRow[]>();
	for (const tc of t.toolCalls) {
		const list = tools.get(tc.messageId) ?? [];
		list.push(tc);
		tools.set(tc.messageId, list);
	}
	const turns: Turn[] = [];
	const byRun = new Map<string, Turn>();
	for (const m of [...t.messages].sort((a, b) => a.seq - b.seq)) {
		if (m.role === 'user') {
			const run = m.runId ? (runs.get(m.runId) ?? null) : null;
			const turn: Turn = { key: m.id, user: m, run, steps: [], live: null };
			turns.push(turn);
			if (m.runId) byRun.set(m.runId, turn);
		} else if (m.role === 'assistant') {
			let turn = m.runId ? byRun.get(m.runId) : undefined;
			if (!turn) {
				turn = { key: m.id, user: null, run: m.runId ? (runs.get(m.runId) ?? null) : null, steps: [], live: null };
				turns.push(turn);
				if (m.runId) byRun.set(m.runId, turn);
			}
			turn.steps.push({ message: m, tools: tools.get(m.id) ?? [] });
		}
	}
	return turns;
}

function upsertTool(turn: Turn, tool: ToolCallRow) {
	const step = turn.steps.find((s) => s.message.id === tool.messageId) ?? turn.steps.at(-1);
	if (!step) return;
	const i = step.tools.findIndex((x) => x.id === tool.id);
	if (i >= 0) step.tools[i] = tool;
	else step.tools.push(tool);
	if (turn.live) turn.live.pending = turn.live.pending.filter((p) => p.path !== tool.path || p.name !== tool.name);
}

/** Apply a live event in place. Returns false for events that don't change the transcript. */
export function applyEvent(turns: Turn[], ev: ChatEvent, now = Date.now()): boolean {
	if (ev.type === 'runStarted') {
		turns.push({ key: ev.message.id, user: ev.message, run: ev.run, steps: [], live: emptyLive() });
		return true;
	}
	const turn = turns.at(-1);
	if (!turn) return false;
	switch (ev.type) {
		case 'agent': {
			const live = (turn.live ??= emptyLive());
			const e = ev.event;
			switch (e.type) {
				case 'stepStarted':
					live.step = e.step;
					live.text = '';
					live.reasoning = '';
					live.pending = [];
					live.retry = null;
					return true;
				case 'textDelta':
					if (live.reasoningStarted !== null) {
						live.reasoningMs += now - live.reasoningStarted;
						live.reasoningStarted = null;
					}
					live.text += e.text;
					live.retry = null;
					return true;
				case 'reasoningDelta':
					live.reasoningStarted ??= now;
					live.reasoning += e.text;
					live.retry = null;
					return true;
				case 'toolPending': {
					const i = live.pending.findIndex((p) => p.index === e.index);
					const p = { index: e.index, name: e.name, path: e.path ?? (i >= 0 ? live.pending[i].path : null) };
					if (i >= 0) live.pending[i] = p;
					else live.pending.push(p);
					live.retry = null;
					return true;
				}
				case 'retrying':
					live.retry = { attempt: e.attempt, delayMs: e.delayMs, reason: e.reason };
					return true;
				case 'usage':
					live.promptTokens = e.promptTokens;
					live.completionTokens = e.completionTokens;
					return true;
				default:
					return false;
			}
		}
		case 'message':
			turn.steps.push({ message: ev.message, tools: [] });
			if (turn.live) {
				turn.live.text = '';
				turn.live.reasoning = '';
				turn.live.pending = [];
			}
			return true;
		case 'tool':
			upsertTool(turn, ev.tool);
			return true;
		case 'phase': {
			const live = (turn.live ??= emptyLive());
			live.phase = { role: ev.role, model: ev.model, step: ev.step };
			if (turn.run && ev.step === 'act') {
				turn.run = { ...turn.run, role: ev.role, modelName: ev.model, providerName: ev.provider };
			}
			return true;
		}
		case 'runFinished':
			turn.run = ev.run;
			turn.live = null;
			return true;
		case 'named':
			return false;
	}
	return false;
}

const ARTIFACT = /<artifact\b[^>]*>[\s\S]*?<\/artifact>/g;

/** Reply text without `<artifact>` blocks (shown as tool rows), cut at an unfinished one. */
export function displayText(text: string): string {
	let out = text.replace(ARTIFACT, '');
	const open = out.search(/<artifact\b/);
	if (open >= 0) out = out.slice(0, open);
	return out.replace(/\n{3,}/g, '\n\n').trim();
}

/** Short tool verb for a row, e.g. "Wrote", "Edited", "Read". */
export function toolVerb(t: Pick<ToolCallRow, 'name' | 'status' | 'summary'>, running = false): string {
	if (!running && t.status === 'error') return t.summary || `${t.name} failed`;
	switch (t.name) {
		case 'write_file':
			return running ? 'Writing' : t.summary.startsWith('Created') ? 'Created' : 'Wrote';
		case 'edit_file':
			return running ? 'Editing' : 'Edited';
		case 'read_file':
			return running ? 'Reading' : 'Read';
		case 'list_files':
			return running ? 'Listing files' : 'Listed files';
		case 'read_design_system':
			return running ? 'Reading design system' : 'Read design system';
		case 'read_motion':
			return running ? 'Reading animations' : 'Read animations';
		case 'write_motion':
			return running ? 'Writing animations' : t.summary.includes('no change') ? 'Animations unchanged' : 'Wrote animations';
		default:
			return t.name;
	}
}

export function formatTokens(n: number): string {
	if (n < 1000) return String(n);
	if (n < 100_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, '')}k`;
	return `${Math.round(n / 1000)}k`;
}

export function formatDuration(ms: number): string {
	if (ms < 1000) return `${Math.max(1, Math.round(ms / 100) / 10)}s`;
	const s = Math.round(ms / 1000);
	return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

/** Steps grouped by consecutive role: a sub-header shows when the role changes. */
export interface StepGroup {
	role: AgentRole | null;
	model: string | null;
	steps: Step[];
}

export function groupSteps(steps: Step[]): StepGroup[] {
	const out: StepGroup[] = [];
	for (const st of steps) {
		const role = st.message.agentRole ?? null;
		const last = out.at(-1);
		if (last && last.role === role && last.model === st.message.model) last.steps.push(st);
		else out.push({ role, model: st.message.model, steps: [st] });
	}
	return out;
}
