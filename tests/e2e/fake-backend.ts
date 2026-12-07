import type { Page } from '@playwright/test';

/**
 * A fake Tauri backend for UI tests in a plain browser: answers the provider,
 * model, chat and usage commands from in-page state and streams Channel messages
 * like the real IPC does. The real commands are covered by Rust tests and the
 * native self-test (`/dev/selftest`).
 */
/** A real folder registered with preview-devserver, shown as a project (its files copied in). */
export interface LinkedProject {
	id: string;
	name: string;
	files: Record<string, string>;
}

export async function installFakeBackend(
	page: Page,
	opts: { onboarded?: boolean; seedProjects?: boolean; agentModel?: boolean; tours?: boolean; linked?: LinkedProject; seedUsage?: boolean } = {}
) {
	// Guided tours would cover the screens other suites drive: mark them seen
	// once per test unless the test is about them.
	if (!opts.tours) {
		await page.addInitScript(() => {
			// Not inside the (sandboxed) preview frame.
			if (window.top !== window) return;
			if (!sessionStorage.getItem('fake.tours')) {
				sessionStorage.setItem('fake.tours', '1');
				localStorage.setItem('kiln.tours.v1', JSON.stringify({ seen: ['app', 'studio', 'animate'] }));
			}
		});
	}
	await page.addInitScript(({ onboarded, seedProjects, agentModel, linked, seedUsage }: { onboarded: boolean; seedProjects: boolean; agentModel: boolean; linked: LinkedProject | null; seedUsage: boolean }) => {
		if (window.top !== window) return;
		type Row = Record<string, unknown>;
		/** A revision: its files, plus what History shows about it. */
		type FakeRev = { label: string; files: Record<string, string>; at: number; source?: string; checkpoint?: string | null; note?: string | null; prompt?: string };
		const callbacks = new Map<number, (m: unknown) => void>();
		let nextCb = 1;
		const now = () => Date.now();
		const state = {
			providers: [] as Row[],
			models: [] as Row[],
			usage: [] as Row[],
			keys: new Map<string, string>(),
			settings: { defaultModelId: null as string | null, onboarded, secretsFile: '/Users/test/Library/Application Support/com.kiln.app/secrets.json' as string | null, secretsCustom: false },
			cancelled: new Set<string>(),
			calls: [] as { cmd: string; args: Row }[],
			projects: [] as Row[],
			/** Per project: revisions (full file maps), HEAD index and the current files. */
			repos: {} as Record<string, { revs: FakeRev[]; head: number; files: Record<string, string> }>,
			defaultDs: 'editorial',
			/** Role models per scope ('app' or a project id), the routing settings and chat pins. */
			roles: { app: {} } as Record<string, Record<string, string>>,
			routing: { editorMaxTargets: 5, escalate: true, editorMaxFiles: 2, editorMaxLines: 120, planApply: false, visionPrepass: true },
			pins: {} as Record<string, Row | null>,
			planApply: {} as Record<string, boolean | null>,
			/** Per project chat: messages, tool calls and runs, as the real store keeps them. */
			chats: {} as Record<string, { title: string; messages: Row[]; toolCalls: Row[]; runs: Row[] }>,
			/** Per project: compactions (undone ones keep undoneAt). */
			compactions: {} as Record<string, Row[]>,
			agentSettings: { maxSteps: 24, maxTokens: 400000, autoCompact: true, compactAt: 85, keepTurns: 4, askBeforeOverwrite: true },
			/** Simulated context: tokens per message still sent (tests raise it to fill the window). */
			ctxPerMessage: 400,
			/** Per project: comments, with anchors from preview-devserver for a linked project. */
			comments: {} as Record<string, Row[]>,
			/** Animate saves: label, spec and the files written. */
			motionWrites: [] as Row[],
			/** The library folder preview-devserver keeps for this test, and the craft guides chosen. */
			libNs: `t${Math.random().toString(36).slice(2, 10)}`,
			idBase: Math.floor(Math.random() * 900_000) * 1000,
			craft: null as string[] | null,
			/** What the next folder picker returns. */
			nextFolder: null as string | null,
			/** M14: usage retention and soft limit, names for seeded usage rows, storage numbers. */
			usageSettings: { retentionMonths: 12, budget: null as Row | null },
			usageNames: { projects: {} as Record<string, string>, chats: {} as Record<string, string> },
			storage: { unusedBlobs: 3, unusedBytes: 48_000 },
			seeded: false,
			usageSeeded: false
		};
		// Survive full page loads within a test (sessionStorage is per tab).
		const saved = sessionStorage.getItem('kiln-fake');
		if (saved) {
			const o = JSON.parse(saved);
			Object.assign(state, o, { keys: new Map(o.keys), cancelled: new Set(o.cancelled) });
		}
		const persist = () =>
			sessionStorage.setItem('kiln-fake', JSON.stringify({ ...state, keys: [...state.keys], cancelled: [...state.cancelled] }));
		(window as unknown as { __fake: typeof state }).__fake = state;
		(window as unknown as { __fakePersist: () => void }).__fakePersist = () => persist();
		let seq = state.providers.length + state.models.length + 100;
		// A random base per test: preview-devserver serves projects by id, across parallel tests.
		const id = () => `id${state.idBase + seq++}`;
		const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

		// ---- projects -------------------------------------------------------
		const DS = [
			{ id: 'editorial', name: 'Editorial', description: 'Warm paper, serif display', mode: 'light', swatches: { bg: '#f7f1e6', surface: '#fffaf1', text: '#2a2118', muted: '#6b5e4f', accent: '#b4532a', soft: '#e6d8bf' }, fonts: { display: 'Instrument Serif', body: 'Inter' }, radius: '6px' },
			{ id: 'mono', name: 'Mono', description: 'Dark, technical', mode: 'dark', swatches: { bg: '#0f1115', surface: '#161a20', text: '#e5e7eb', muted: '#9ca3af', accent: '#22d3ee', soft: '#1f2937' }, fonts: { display: 'Inter', body: 'Inter' }, radius: '4px' },
			{ id: 'paper', name: 'Paper', description: 'Light and calm', mode: 'light', swatches: { bg: '#fbfbf8', surface: '#ffffff', text: '#1f2a1f', muted: '#5f6b5f', accent: '#1f9d55', soft: '#dcfce7' }, fonts: { display: 'Inter', body: 'Inter' }, radius: '10px' }
		];
		const hash = (t: string) => {
			let h = 0x811c9dc5;
			for (let i = 0; i < t.length; i++) h = Math.imul(h ^ t.charCodeAt(i), 16777619) >>> 0;
			return h.toString(16).padStart(8, '0').repeat(8);
		};
		const kindOf = (p: string) => (p.endsWith('.html') ? 'html' : p.endsWith('.css') ? 'css' : p.endsWith('.js') ? 'js' : 'text');
		const slug = (n: string) => n.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'project';
		const titleOf = (brief: string | null | undefined, kind: string) =>
			(brief ?? '').split(/[.:,\n]/)[0].trim().replace(/^(a|an|the) /i, '').split(/\s+/).slice(0, 6).join(' ').replace(/^./, (c) => c.toUpperCase()) ||
			`Untitled ${kind}`;
		const info = (p: Row) => ({ project: structuredClone(p), missing: false, folder: `~/Documents/Kiln Projects/${slug(p.name as string)}` });
		const proj = (pid: unknown) => {
			const p = state.projects.find((x) => x.id === pid && !x.trashedAt);
			if (!p) throw { kind: 'notFound', message: `project ${pid}` };
			return p;
		};
		/** A revision as the History commands return it (the fake history is a line, not a tree). */
		const revRow = (pid: string, i: number) => {
			const r = state.repos[pid];
			const v = r.revs[i];
			const prev = i > 0 ? r.revs[i - 1].files : {};
			const paths = [...new Set([...Object.keys(prev), ...Object.keys(v.files)])].filter((k) => prev[k] !== v.files[k]).sort();
			return {
				id: `${pid}-r${i}`,
				projectId: pid,
				parentId: i > 0 ? `${pid}-r${i - 1}` : null,
				seq: i + 1,
				source: v.source ?? (i === 0 ? 'create' : 'manual'),
				label: v.label,
				checkpoint: v.checkpoint ?? null,
				note: v.note ?? null,
				runId: v.prompt ? `run-${pid}-${i}` : null,
				filesAdded: paths.filter((k) => !(k in prev)).length,
				filesChanged: paths.filter((k) => k in prev && k in v.files).length,
				filesRemoved: paths.filter((k) => !(k in v.files)).length,
				paths,
				createdAt: v.at
			};
		};
		const revIndex = (pid: string, revId: unknown) => {
			const i = Number(String(revId).split('-r').pop());
			if (!(String(revId).startsWith(`${pid}-r`)) || !state.repos[pid].revs[i]) throw { kind: 'notFound', message: `revision ${revId}` };
			return i;
		};
		const historyOf = (pid: string) => {
			const r = state.repos[pid];
			const head = r.revs[r.head];
			return {
				head: revRow(pid, r.head),
				canUndo: r.head > 0,
				canRedo: r.head < r.revs.length - 1,
				undoLabel: r.head > 0 ? head.label : null,
				redoLabel: r.head < r.revs.length - 1 ? r.revs[r.head + 1].label : null,
				revisions: r.revs.length
			};
		};
		const filesOf = (pid: string) =>
			Object.keys(state.repos[pid].files)
				.sort((a, b) => (kindOf(a) === kindOf(b) ? a.localeCompare(b) : kindOf(a) === 'html' ? -1 : kindOf(b) === 'html' ? 1 : a.localeCompare(b)))
				.map((path) => ({ path, size: state.repos[pid].files[path].length, kind: kindOf(path) }));
		function newProject(input: Row, at = now()) {
			const kind = (input.kind as string) ?? 'prototype';
			const p: Row = {
				id: id(), name: (input.name as string) || titleOf(input.brief as string, kind), kind, designSystemId: input.designSystemId ?? state.defaultDs,
				modelId: null, root: '/fake', entry: 'index.html', brief: input.brief ?? null, headRevisionId: null, createdAt: at, updatedAt: at, openedAt: null, trashedAt: null,
				skillId: input.skillId ?? null, dsDraft: input.dsDraft ?? null
			};
			const files = (input.files as Record<string, string> | undefined) ?? {
				'index.html': `<!doctype html>\n<html>\n<head><link rel="stylesheet" href="tokens.css"><link rel="stylesheet" href="styles.css"></head>\n<body>\n  <h1>${p.name}</h1>\n</body>\n</html>\n`,
				'styles.css': 'body {\n  margin: 0;\n  color: var(--color-text);\n}\n',
				'tokens.css': ':root {\n  --color-text: #222;\n}\n'
			};
			state.projects.unshift(p);
			state.repos[p.id as string] = { revs: [{ label: `Created from the ${kind} template`, files: { ...files }, at }], head: 0, files };
			return p;
		}
		if (seedProjects && !state.seeded) {
			state.seeded = true;
			const day = 86_400_000;
			newProject({ name: 'Fieldnote landing', kind: 'landing', designSystemId: 'editorial' }, now() - 2 * day);
			newProject({ name: 'Ops dashboard', kind: 'dashboard', designSystemId: 'mono' }, now() - day);
			newProject({ name: 'Board deck', kind: 'deck', designSystemId: 'paper' }, now() - 3 * day);
		}
		if (linked && !state.projects.some((p) => p.id === linked.id)) {
			const at = now();
			state.projects.unshift({
				id: linked.id, name: linked.name, kind: 'landing', designSystemId: state.defaultDs, modelId: null, root: '/linked', entry: 'index.html',
				brief: null, headRevisionId: null, createdAt: at, updatedAt: at, openedAt: null, trashedAt: null, skillId: null, dsDraft: null
			});
			state.repos[linked.id] = { revs: [{ label: 'Opened', files: { ...linked.files }, at }], head: 0, files: { ...linked.files } };
		}
		const restore = (pid: string, to: number) => {
			const r = state.repos[pid];
			const before = r.files;
			r.head = to;
			r.files = { ...r.revs[to].files };
			const changed = [...new Set([...Object.keys(before), ...Object.keys(r.files)])].filter((k) => before[k] !== r.files[k]);
			return { history: historyOf(pid), changed };
		};

		if (agentModel && !state.providers.length) {
			state.providers.push({ id: 'prov-agent', kind: 'openai', name: 'Fake', baseUrl: 'https://fake.test/v1', keyHint: '…mock', headers: [], azureApiVersion: null, azureV1Route: false, allowPrivateNetwork: false, lastTest: null, createdAt: now() });
			const m = addModel('prov-agent', 'fake-agent', 'manual');
			Object.assign(m, { toolsDetected: true, visionDetected: false, contextWindow: 200000 });
			const mini = addModel('prov-agent', 'fake-mini', 'manual');
			Object.assign(mini, { toolsDetected: true, visionDetected: false, contextWindow: 128000 });
			const eyes = addModel('prov-agent', 'fake-eyes', 'manual');
			Object.assign(eyes, { toolsDetected: true, visionDetected: true, contextWindow: 128000 });
			state.settings.defaultModelId = m.id as string;
			state.roles.app = { editor: mini.id as string, vision: eyes.id as string };
		}

		// ---- roles ----------------------------------------------------------
		const ROLE_KEYS = ['lead', 'editor', 'vision', 'motion', 'utility'];
		const modelById = (mid: unknown) => state.models.find((m) => m.id === mid) ?? null;
		const resolveRole = (pid: string | null, role: string): { model: Row; source: string } | null => {
			const pick = (id: string | undefined, source: string) => (id && modelById(id) ? { model: modelById(id)!, source } : null);
			const r = (pid ? pick(state.roles[pid]?.[role], 'project') : null) ?? pick(state.roles.app[role], 'app');
			if (r) return r;
			if (role !== 'lead') {
				const lead = resolveRole(pid, 'lead');
				return lead ? { ...lead, source: 'sameAsLead' } : null;
			}
			return pick(state.settings.defaultModelId ?? undefined, 'defaultModel');
		};
		const roleInfos = (pid: string | null) =>
			ROLE_KEYS.map((role) => {
				const r = resolveRole(pid, role);
				return {
					role,
					modelId: state.roles[pid ?? 'app']?.[role] ?? null,
					effective: r ? structuredClone(r.model) : null,
					providerName: r ? 'Fake' : null,
					source: r?.source ?? null,
					warnings: role === 'vision' && r && !r.model.visionDetected ? [`${r.model.name}: no image input. Images can't be read.`] : []
				};
			});
		const routeOf = (pid: string, req: Row) => {
			const chat = state.chats[pid];
			const pin = (req.pin as Row | null) ?? state.pins[pid] ?? null;
			const text = String(req.text ?? '');
			let route: { role: string; reason: string; auto: boolean };
			if (req.escalated) route = { role: 'lead', reason: 'escalated from the Editor', auto: false };
			else if (pin?.kind === 'role') route = { role: pin.role as string, reason: 'pinned', auto: false };
			else if (Number(req.motionComments) > 0) route = { role: 'motion', reason: `${req.motionComments} timeline comment${Number(req.motionComments) > 1 ? 's' : ''}`, auto: true };
			else if (/animat|motion|stagger/i.test(text)) route = { role: 'motion', reason: 'motion request', auto: true };
			else if (!chat?.messages.some((m) => m.role === 'user') && !(Number(req.selected) > 0)) route = { role: 'lead', reason: 'new brief', auto: true };
			else if (/redesign|restyle/i.test(text)) route = { role: 'lead', reason: 'page-wide change', auto: true };
			else if (Number(req.selected) > 0) route = { role: 'editor', reason: `${req.selected} selected element${Number(req.selected) > 1 ? 's' : ''}`, auto: true };
			else route = { role: 'lead', reason: 'open-ended request', auto: true };
			let acting = resolveRole(pid, route.role);
			if (pin?.kind === 'model' && modelById(pin.modelId)) {
				acting = { model: modelById(pin.modelId)!, source: 'pinned' };
				route = { ...route, reason: 'model chosen in the menu', auto: false };
			}
			const vision = Number(req.images) > 0 && acting && !acting.model.visionDetected ? resolveRole(pid, 'vision') : null;
			return {
				...route,
				model: acting ? structuredClone(acting.model) : null,
				providerName: acting ? 'Fake' : null,
				source: acting?.source ?? null,
				vision: vision && vision.model.visionDetected ? structuredClone(vision.model) : null,
				visionMissing: false
			};
		};

		// ---- agent ----------------------------------------------------------
		const chatOf = (pid: string) => (state.chats[pid] ??= { title: 'Chat', messages: [], toolCalls: [], runs: [] });
		const message = (pid: string, runId: string, role: string, text: string): Row => {
			const c = chatOf(pid);
			const m = { id: id(), chatId: `chat-${pid}`, runId, seq: c.messages.length + 1, role, text, reasoning: '', toolCallId: null, notice: null as string | null, model: role === 'assistant' ? 'fake-agent' : null, agentRole: null as string | null, attachments: [] as Row[], compactedBy: null as string | null, createdAt: now() };
			c.messages.push(m);
			return m;
		};

		// ---- context and compaction --------------------------------------
		const activeCompactions = (pid: string) => (state.compactions[pid] ?? []).filter((x) => !x.undoneAt);
		const openTurns = (pid: string) => chatOf(pid).messages.filter((m) => m.role === 'user' && !m.compactedBy);
		/** Tokens of the next request: a base plus each message still sent, plus the summary. */
		const ctxUsed = (pid: string, skip: string | null = null) => {
			const sent = chatOf(pid).messages.filter((m) => m.role !== 'tool' && (!m.compactedBy || m.compactedBy === skip));
			const summary = activeCompactions(pid).filter((x) => x.id !== skip).length ? 900 : 0;
			return 1200 + sent.length * state.ctxPerMessage + summary;
		};
		const windowOf = (pid: string) => (routeOf(pid, { text: '' }).model?.contextWindow as number | null) ?? 128000;
		const pct = (used: number, w: number) => Math.round((used / w) * 1000) / 10;
		function contextOf(pid: string, req: Row) {
			const routed = routeOf(pid, { text: req.text ?? '', selected: ((req.selection as Row[]) ?? []).length, images: req.images ?? 0, pin: req.pin ?? null });
			if (!routed.model) return null;
			const w = (routed.model.contextWindow as number | null) ?? 128000;
			const attachments = ((req.selection as Row[]) ?? []).length * 300 + ((req.images as number) ?? 0) * 765;
			const used = ctxUsed(pid) + attachments;
			const latest = activeCompactions(pid).at(-1);
			const undoTokens = latest ? ctxUsed(pid, latest.id as string) : 0;
			const history = used - 1200 - attachments;
			return {
				role: routed.role, model: structuredClone(routed.model), providerName: 'Fake', window: w, windowKnown: routed.model.contextWindow != null,
				used, percent: pct(used, w),
				parts: { system: 900, designSystem: 300, files: 0, history, attachments, reserve: 8192 },
				designSystem: 'Editorial', exact: false, calibrated: true, compacted: !!latest,
				compactable: openTurns(pid).length >= 2,
				undo: latest ? { compactionId: latest.id, tokens: undoTokens, fits: undoTokens + 8192 <= w } : null,
				settings: structuredClone(state.agentSettings),
				utilityModel: 'fake-mini',
				others: []
			};
		}
		function compactNow(pid: string, auto: boolean) {
			const turns = openTurns(pid);
			if (turns.length < 2) throw { kind: 'invalid', message: 'nothing to compact yet: the chat has only one turn' };
			const keep = Math.min(state.agentSettings.keepTurns, turns.length - 1);
			const cut = turns[turns.length - keep].seq as number;
			const before = ctxUsed(pid);
			const cid = id();
			let n = 0;
			for (const m of chatOf(pid).messages) if (!m.compactedBy && (m.seq as number) < cut) {
				m.compactedBy = cid;
				n++;
			}
			const row = {
				id: cid, chatId: `chat-${pid}`, summary: '## Decisions made\n- Landing page with a hero and three cards.\n\n## User preferences\n- Tight spacing.',
				tokensBefore: before, tokensAfter: 0, auto, threshold: auto ? state.agentSettings.compactAt : null, model: 'fake-mini',
				messages: n, keptTurns: keep, createdAt: now(), undoneAt: null
			};
			(state.compactions[pid] ??= []).push(row);
			row.tokensAfter = ctxUsed(pid);
			state.usage.unshift({ id: state.usage.length + 1, at: now(), projectId: pid, chatId: `chat-${pid}`, messageId: null, runId: null, role: 'utility', purpose: 'compaction', providerId: 'p', providerName: 'Fake', model: 'fake-mini', promptTokens: 3100, completionTokens: 220, cachedTokens: 0, reasoningTokens: null, estimated: false, ttftMs: 90, latencyMs: 700, status: 'ok', httpStatus: 200, errorCode: null, retries: 0, costUsd: 0.0012 });
			return structuredClone(row);
		}

		/** Tauri event listeners registered through plugin:event|listen. */
		const listeners: { event: string; handler: number; id: number }[] = [];
		function emit(event: string, payload: unknown) {
			for (const l of listeners) if (l.event === event) callbacks.get(l.handler)?.({ event, id: l.id, payload });
		}
		const historyTimers: Record<string, ReturnType<typeof setTimeout>> = {};

		function send(ch: { id: number }, message: unknown, index: number) {
			callbacks.get(ch.id)?.({ index, message });
		}

		function addModel(providerId: string, name: string, source: string) {
			let m = state.models.find((x) => x.providerId === providerId && x.name === name);
			if (!m) {
				m = {
					id: id(), providerId, name, source, toolsDetected: null, visionDetected: null, streamUsage: null,
					toolsOverride: null, visionOverride: null, contextWindow: name.startsWith('fake-gpt') ? 128000 : null,
					maxOutput: null, tokenParam: 'max_tokens', priceIn: null, priceOut: null, priceCached: null, apiOverride: null, apiDetected: null,
					lastTestedAt: null, createdAt: now()
				};
				state.models.push(m);
			}
			return m;
		}

		function logUsage(p: Row, model: string, purpose: string, status: string, extra: Row = {}) {
			const u = {
				id: state.usage.length + 1, at: now(), projectId: null, chatId: purpose === 'chat' ? 'scratch' : null, messageId: null,
				runId: null, role: null, purpose, providerId: p.id, providerName: p.name, model, promptTokens: 24, completionTokens: 12,
				cachedTokens: 0, reasoningTokens: null, estimated: status === 'cancelled', ttftMs: 120, latencyMs: 640, status,
				httpStatus: 200, errorCode: status === 'cancelled' ? 'cancelled' : null, retries: 0, costUsd: null, ...extra
			};
			state.usage.unshift(u);
			return u;
		}

		/** A usage row with the names the Usage page shows. */
		const entry = (u: Row) => {
			const p = state.projects.find((x) => x.id === u.projectId);
			const pname = (p?.name as string | undefined) ?? (u.projectId ? (state.usageNames.projects[u.projectId as string] ?? null) : null);
			const ctitle = u.chatId ? (state.usageNames.chats[u.chatId as string] ?? null) : null;
			return { row: structuredClone(u), projectName: pname, chatTitle: ctitle };
		};
		/** M14: 20 days of agent calls across two projects, plus one of each odd case today. */
		if (seedUsage && !state.usageSeeded) {
			state.usageSeeded = true;
			Object.assign(state.usageNames.projects, { up1: 'Fieldnote landing page', up2: 'Q4 board deck' });
			Object.assign(state.usageNames.chats, { uc1: 'Hero polish', uc2: 'Initial draft', uc3: 'Deck outline' });
			const day = 86_400_000;
			const base = new Date();
			base.setHours(12, 0, 0, 0);
			let n = 1;
			const row = (at: number, projectId: string, chatId: string, role: string | null, providerName: string, model: string, tin: number, tout: number, cached: number, cost: number | null, extra: Row = {}) => ({
				id: n++, at, projectId, chatId, messageId: null, runId: `run${n}`, role, purpose: 'agent', providerId: 'pv', providerName, model,
				promptTokens: tin, completionTokens: tout, cachedTokens: cached, reasoningTokens: null, estimated: false, ttftMs: 400 + (n % 7) * 50,
				latencyMs: 2000 + (n % 5) * 400, status: 'ok', httpStatus: 200, errorCode: null, retries: 0, costUsd: cost, ...extra
			});
			const rows: Row[] = [];
			for (let d = 0; d < 20; d++) {
				const t = base.getTime() - d * day;
				rows.push(row(t - 3_600_000, 'up1', 'uc1', 'editor', 'Azure — prod', 'gpt-4.1-mini', 14_000, 1_200, 9_000, 0.02));
				rows.push(row(t - 1_800_000, 'up1', 'uc2', 'lead', 'Local LiteLLM', 'claude-sonnet', 60_000, 8_000, 30_000, 0.3));
				rows.push(row(t, 'up2', 'uc3', 'utility', 'Local LiteLLM', 'qwen2.5-coder', 3_000, 200, 0, null, { estimated: true }));
			}
			const today = base.getTime() + 1_800_000;
			rows.push(row(today, 'up1', 'uc1', 'editor', 'Azure — sandbox', 'gpt-4o-mini', 0, 0, 0, null, { status: 'error', httpStatus: 401, errorCode: 'auth', ttftMs: null, latencyMs: 180 }));
			rows.push(row(today + 1, 'up1', 'uc1', 'lead', 'Local LiteLLM', 'claude-sonnet', 50_000, 1_400, 30_000, 0.2, { status: 'cancelled', httpStatus: null, errorCode: 'cancelled' }));
			rows.push(row(today + 2, 'up1', 'uc1', 'utility', 'Local LiteLLM', 'qwen2.5-coder', 96_000, 2_800, 0, null, { purpose: 'compaction', estimated: true }));
			rows.push(row(today + 3, 'up1', 'uc1', 'vision', 'Azure — prod', 'gpt-4o', 4_300, 600, 0, 0.01, { purpose: 'vision', retries: 1 }));
			// Older than 30 days: only the 90-day range shows them.
			rows.push(row(base.getTime() - 40 * day, 'up2', 'uc3', 'lead', 'Local LiteLLM', 'claude-sonnet', 40_000, 5_000, 0, 0.25));
			rows.push(row(base.getTime() - 45 * day, 'up2', 'uc3', 'editor', 'Azure — prod', 'gpt-4.1-mini', 10_000, 900, 0, 0.01));
			state.usage = rows.sort((a, b) => (b.at as number) - (a.at as number));
		}

		const handlers: Record<string, (a: Row) => unknown> = {
			app_info: () => ({ version: '0.0.1', tauriVersion: '2', os: 'macos', arch: 'aarch64' }),
			dev_startup: () => null,
			dev_log: () => null,
			preview_asset_mode: () => 'fullyLocal',
			set_preview_asset_mode: () => null,
			app_settings: () => ({ ...state.settings }),
			set_onboarded: (a) => ((state.settings.onboarded = a.done as boolean), null),
			set_default_model: (a) => ((state.settings.defaultModelId = a.modelId as string), null),
			list_providers: () => structuredClone(state.providers),
			list_models: (a) => structuredClone(state.models.filter((m) => !a.providerId || m.providerId === a.providerId)),
			usage_recent: () => structuredClone(state.usage),
			usage_entries: (a) => {
				const since = a.days ? now() - (a.days as number) * 86_400_000 : 0;
				return state.usage.filter((u) => (u.at as number) >= since).map(entry);
			},
			usage_export_csv: (a) => {
				const q = a.query as Row;
				const since = q.days ? now() - (q.days as number) * 86_400_000 : 0;
				return state.usage.filter(
					(u) =>
						(u.at as number) >= since &&
						(!q.projectId || u.projectId === q.projectId) &&
						(!q.chatId || u.chatId === q.chatId) &&
						(!q.model || u.model === q.model) &&
						(!q.providerName || u.providerName === q.providerName) &&
						(!q.role || u.role === q.role)
				).length;
			},
			usage_clear: () => {
				const n = state.usage.length;
				state.usage = [];
				return n;
			},
			usage_settings: () => structuredClone(state.usageSettings),
			usage_set_settings: (a) => {
				const s = a.settings as typeof state.usageSettings;
				if (s.budget && !((s.budget.limitUsd as number) > 0)) throw { kind: 'invalid', message: 'Set a limit above $0.' };
				state.usageSettings = structuredClone(s);
				if (s.retentionMonths) {
					const cut = now() - s.retentionMonths * 30 * 86_400_000;
					state.usage = state.usage.filter((u) => (u.at as number) >= cut);
				}
				return structuredClone(state.usageSettings);
			},
			usage_budget_status: () => {
				const b = state.usageSettings.budget;
				if (!b) return null;
				const recent = state.usage.filter((u) => (u.at as number) >= now() - 30 * 86_400_000 && u.costUsd != null);
				let used = 0;
				let projectId: string | null = null;
				if (b.perProject) {
					const per: Record<string, number> = {};
					for (const u of recent) if (u.projectId) per[u.projectId as string] = (per[u.projectId as string] ?? 0) + (u.costUsd as number);
					for (const [k, v] of Object.entries(per)) if (v > used) [used, projectId] = [v, k];
				} else used = recent.reduce((a, u) => a + (u.costUsd as number), 0);
				const limit = b.limitUsd as number;
				return {
					budget: structuredClone(b), usedUsd: used, projectId, projectName: projectId ? (state.usageNames.projects[projectId] ?? null) : null,
					warn: used >= (limit * (b.warnPct as number)) / 100, over: used >= limit
				};
			},
			storage_report: () => ({
				projectsDir: '/Users/test/Documents/Kiln Projects', appDir: '/Users/test/Library/Application Support/com.kiln.app',
				projectsBytes: 820_000_000, historyBytes: 340_000_000, libraryBytes: 140_000_000, databaseBytes: 12_000_000, otherBytes: 3_000_000,
				unusedBlobs: state.storage.unusedBlobs, unusedBytes: state.storage.unusedBytes, usageRows: state.usage.length
			}),
			storage_clean: () => {
				const r = { removed: state.storage.unusedBlobs, freedBytes: state.storage.unusedBytes };
				state.storage = { unusedBlobs: 0, unusedBytes: 0 };
				return r;
			},
			storage_reveal: () => null,
			set_secrets_dir: (a) => {
				const dir = (a.dir as string | null) ?? '/Users/test/Library/Application Support/com.kiln.app';
				state.settings.secretsFile = `${dir}/secrets.json`;
				state.settings.secretsCustom = a.dir != null;
				return state.settings.secretsFile;
			},
			save_provider: (a) => {
				const input = a.input as Row;
				let p = state.providers.find((x) => x.id === input.id);
				if (!p) {
					p = { id: id(), createdAt: now(), lastTest: null };
					state.providers.push(p);
				}
				const key = input.apiKey as string | null;
				if (key) state.keys.set(p.id as string, key);
				if (key === '') state.keys.delete(p.id as string);
				const k = state.keys.get(p.id as string);
				Object.assign(p, {
					kind: input.kind, name: input.name, baseUrl: input.baseUrl, azureApiVersion: input.azureApiVersion ?? null,
					azureV1Route: input.azureV1Route, allowPrivateNetwork: input.allowPrivateNetwork, updatedAt: now(),
					headers: (input.headers as Row[]).map((h) => ({ name: h.name, secret: h.secret, value: h.secret ? null : h.value })),
					keyHint: k ? (k.length >= 8 ? k.slice(-4) : 'set') : null
				});
				return structuredClone(p);
			},
			delete_provider: (a) => {
				state.providers = state.providers.filter((p) => p.id !== a.id);
				state.models = state.models.filter((m) => m.providerId !== a.id);
				return null;
			},
			add_model: (a) => {
				const p = state.providers.find((x) => x.id === a.providerId)!;
				return structuredClone(addModel(a.providerId as string, a.name as string, p.kind === 'azure' ? 'deployment' : 'manual'));
			},
			update_model: (a) => {
				const m = state.models.find((x) => x.id === a.id)!;
				Object.assign(m, a.patch as Row);
				return structuredClone(m);
			},
			delete_model: (a) => ((state.models = state.models.filter((m) => m.id !== a.id)), null),
			refresh_models: (a) => structuredClone(state.models.filter((m) => m.providerId === a.providerId)),
			chat_cancel: (a) => (state.cancelled.add(a.requestId as string), true),

			preview_origin: () => 'http://127.0.0.1:4310',
			list_projects: () => state.projects.filter((p) => !p.trashedAt).map(info),
			get_project: (a) => info(proj(a.id)),
			list_design_systems: () => ({ items: structuredClone(DS), defaultId: state.defaultDs }),
			set_default_design_system: (a) => ((state.defaultDs = a.id as string), null),
			create_project: (a) => info(newProject(a.input as Row)),
			rename_project: (a) => {
				const p = proj(a.id);
				p.name = a.name;
				return info(p);
			},
			duplicate_project: (a) => {
				const src = proj(a.id);
				const p = newProject({ name: `${src.name} copy`, kind: src.kind, designSystemId: src.designSystemId });
				state.repos[p.id as string].files = { ...state.repos[src.id as string].files };
				return info(p);
			},
			trash_project: (a) => ((proj(a.id).trashedAt = now()), null),
			reveal_project: () => null,
			reveal_path: () => null,
			open_project: (a) => {
				const p = proj(a.id);
				p.openedAt = now();
				return {
					info: info(p),
					files: filesOf(p.id as string),
					history: historyOf(p.id as string),
					chat: { id: `chat-${p.id}`, projectId: p.id, title: 'Chat', createdAt: now(), updatedAt: now() },
					designSystem: structuredClone(DS.find((d) => d.id === p.designSystemId) ?? null)
				};
			},
			close_project: () => null,
			project_files: (a) => filesOf(proj(a.id).id as string),
			read_project_file: (a) => {
				const text = state.repos[proj(a.id).id as string].files[a.path as string];
				if (text === undefined) throw { kind: 'notFound', message: `${a.path}` };
				return { path: a.path, text, hash: hash(text) };
			},
			write_project_file: (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				const cur = r.files[a.path as string];
				if (a.baseHash !== null && (cur === undefined || hash(cur) !== a.baseHash)) throw { kind: 'conflict', message: `${a.path} changed on disk` };
				r.files[a.path as string] = a.text as string;
				// Saves in a burst become one revision, like the real backend.
				const label = `Edited ${a.path}`;
				const head = r.revs[r.head];
				if (r.head > 0 && head.label === label && now() - head.at < 1200 && r.head === r.revs.length - 1) {
					head.files = { ...r.files };
					head.at = now();
				} else {
					r.revs = r.revs.slice(0, r.head + 1);
					r.revs.push({ label, files: { ...r.files }, at: now() });
					r.head = r.revs.length - 1;
				}
				// The real backend records the revision after a pause and announces it.
				clearTimeout(historyTimers[pid]);
				historyTimers[pid] = setTimeout(() => emit('project-history-changed', { projectId: pid, history: historyOf(pid) }), 300);
				return { path: a.path, hash: hash(a.text as string), also: [], notice: null };
			},
			project_history: (a) => historyOf(proj(a.id).id as string),
			chat_transcript: (a) => {
				const pid = proj(a.projectId).id as string;
				const c = chatOf(pid);
				return structuredClone({
					chat: { id: `chat-${pid}`, projectId: pid, title: c.title, createdAt: now(), updatedAt: now() },
					messages: c.messages.filter((m) => m.role !== 'tool'),
					toolCalls: c.toolCalls,
					runs: c.runs,
					model: state.models.find((m) => m.id === state.settings.defaultModelId) ?? null,
					compactions: activeCompactions(pid)
				});
			},
			chat_context: (a) => contextOf(proj(a.projectId).id as string, a.request as Row),
			undo_compaction: (a) => {
				const pid = proj(a.projectId).id as string;
				const latest = activeCompactions(pid).at(-1);
				if (!latest || latest.id !== a.compactionId) throw { kind: 'conflict', message: 'only the latest compaction can be undone' };
				for (const m of chatOf(pid).messages) if (m.compactedBy === latest.id) m.compactedBy = null;
				latest.undoneAt = now();
				return null;
			},
			chat_usage: (a) => {
				const pid = proj(a.projectId).id as string;
				const rows = state.usage.filter((u) => u.chatId === `chat-${pid}`);
				const sum = (k: string) => rows.reduce((n, u) => n + ((u[k] as number) ?? 0), 0);
				const roles = new Map<string, { role: string; tokens: number; requests: number }>();
				for (const u of rows) {
					const r = (u.role as string) ?? 'other';
					const e = roles.get(r) ?? { role: r, tokens: 0, requests: 0 };
					e.tokens += ((u.promptTokens as number) ?? 0) + ((u.completionTokens as number) ?? 0);
					e.requests++;
					roles.set(r, e);
				}
				const priced = rows.filter((u) => u.costUsd != null);
				const all = state.compactions[pid] ?? [];
				return structuredClone({
					chat: { id: `chat-${pid}`, projectId: pid, title: chatOf(pid).title, createdAt: now(), updatedAt: now() },
					totals: {
						requests: rows.length, promptTokens: sum('promptTokens'), completionTokens: sum('completionTokens'), cachedTokens: sum('cachedTokens'),
						reasoningTokens: sum('reasoningTokens'), retried: rows.filter((u) => (u.retries as number) > 0).length,
						errors: rows.filter((u) => u.status === 'error').length, estimated: rows.filter((u) => u.estimated).length,
						costUsd: priced.length ? priced.reduce((n, u) => n + (u.costUsd as number), 0) : null,
						unpriced: rows.filter((u) => u.costUsd == null && u.status === 'ok').length,
						byRole: [...roles.values()].sort((x, y) => y.tokens - x.tokens)
					},
					recent: rows,
					compactions: all.filter((x) => !x.undoneAt).length,
					autoCompactions: all.filter((x) => !x.undoneAt && x.auto).length,
					settings: state.agentSettings
				});
			},
			agent_settings: () => structuredClone(state.agentSettings),
			set_agent_settings: (a) => ((state.agentSettings = a.settings as typeof state.agentSettings), structuredClone(state.agentSettings)),
			role_settings: () => ({ roles: roleInfos(null), routing: structuredClone(state.routing) }),
			set_role_model: (a) => {
				const scope = (a.projectId as string | null) ?? 'app';
				state.roles[scope] ??= {};
				if (a.modelId) state.roles[scope][a.role as string] = a.modelId as string;
				else delete state.roles[scope][a.role as string];
				return null;
			},
			set_routing: (a) => ((state.routing = a.routing as typeof state.routing), null),
			reset_roles: () => ((state.roles.app = {}), null),
			project_roles: (a) => ({
				roles: roleInfos(a.projectId as string),
				planApply: state.planApply[a.projectId as string] ?? null,
				routing: structuredClone(state.routing),
				pin: state.pins[a.projectId as string] ?? null
			}),
			set_project_plan_apply: (a) => ((state.planApply[a.projectId as string] = a.planApply as boolean | null), null),
			set_chat_pin: (a) => ((state.pins[a.projectId as string] = (a.pin as Row) ?? null), null),
			route_message: (a) => routeOf(proj(a.projectId).id as string, a.request as Row),
			agent_cancel: (a) => (state.cancelled.add(`run:${a.projectId}`), true),
			continue_prompt: () => 'Continue where you left off.',
			undo_run: (a) => {
				for (const [pid, c] of Object.entries(state.chats)) {
					const run = c.runs.find((r) => r.id === a.runId);
					if (run) return restore(pid, Math.max(0, state.repos[pid].head - 1));
				}
				throw { kind: 'notFound', message: 'run' };
			},
			undo_project: (a) => {
				const pid = proj(a.id).id as string;
				return restore(pid, Math.max(0, state.repos[pid].head - 1));
			},
			redo_project: (a) => {
				const pid = proj(a.id).id as string;
				return restore(pid, Math.min(state.repos[pid].revs.length - 1, state.repos[pid].head + 1));
			},
			// ---- History ----
			history_brief: (a) => {
				const pid = proj(a.id).id as string;
				const v = state.repos[pid].revs[revIndex(pid, a.revisionId)];
				return { run: v.prompt ? { prompt: v.prompt, model: 'fake-agent', provider: 'Fake' } : null, comments: [] };
			},
			history_checkpoint: (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				const i = a.revisionId ? revIndex(pid, a.revisionId) : r.head;
				const name = String(a.name ?? '').trim();
				r.revs[i].checkpoint = name || null;
				r.revs[i].note = name ? ((a.note as string) ?? null) : null;
				return revRow(pid, i);
			},
			history_restore: (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				const i = revIndex(pid, a.revisionId);
				if (a.checkpointFirst && !r.revs[r.head].checkpoint && i !== r.head) r.revs[r.head].checkpoint = `Before restoring r${i + 1}`;
				const before = r.files;
				r.revs = r.revs.slice(0, r.head + 1);
				r.files = { ...r.revs[i].files };
				const changed = [...new Set([...Object.keys(before), ...Object.keys(r.files)])].filter((k) => before[k] !== r.files[k]);
				if (changed.length) {
					r.revs.push({ label: `Restored revision ${i + 1}`, source: 'restore', files: { ...r.files }, at: now() });
					r.head = r.revs.length - 1;
				}
				return { history: historyOf(pid), changed };
			},
			history_export: (a) => {
				const pid = proj(a.id).id as string;
				const files = state.repos[pid].revs[revIndex(pid, a.revisionId)].files;
				return { path: a.path, files: Object.keys(files).length, bytes: Object.values(files).join('').length, warnings: [] };
			},
			export_project_html: (a) => ({ path: a.path, files: 2, bytes: 8_400, warnings: [] }),
			export_engines: () => ({ builtin: true, chromium: 'Google Chrome', chromiumPath: '/Applications/Google Chrome.app' }),
			export_project_pdf: (a) => {
				const o = a.options as Row;
				const slides = proj(a.id).kind === 'deck' ? 4 : 0;
				const pages = o.layout === 'slides' ? Math.max(1, slides) : o.layout === 'page' ? 1 : 2;
				return { path: a.path, files: 1, bytes: 182_000, warnings: [], pages };
			},
			export_project_png: (a) => ({ path: a.path, files: 1, bytes: 410_000, warnings: [], pages: null }),
			export_project_zip: (a) => ({ path: a.path, files: Object.keys(state.repos[proj(a.id).id as string].files).length, bytes: 8_500, warnings: [] }),
			'plugin:dialog|save': (a) => `/Users/test/Desktop/${((a.options as Row)?.defaultPath as string) ?? 'export'}`,
			'plugin:dialog|open': () => {
				const f = state.nextFolder;
				state.nextFolder = null;
				return f;
			},
			'plugin:event|listen': (a) => {
				const l = { event: a.event as string, handler: a.handler as number, id: nextCb++ };
				listeners.push(l);
				return l.id;
			},
			'plugin:event|unlisten': (a) => {
				const i = listeners.findIndex((l) => l.id === a.eventId);
				if (i >= 0) listeners.splice(i, 1);
				return null;
			}
		};

		/** The preview's element map and sources come from preview-devserver, which runs the real Rust code. */
		const devserver = async (path: string, q: Record<string, unknown>) => {
			const r = await fetch(`http://127.0.0.1:4310${path}?${new URLSearchParams(q as Record<string, string>)}`);
			const body = await r.json();
			if (!r.ok) throw { kind: body.kind ?? 'preview', message: body.message ?? r.statusText };
			return body;
		};
		const post = async (path: string, body: Row) => {
			const r = await fetch(`http://127.0.0.1:4310${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
			const out = await r.json();
			if (!r.ok) throw { kind: out.kind ?? 'preview', message: out.message ?? r.statusText };
			return out;
		};
		const commentView = (c: Row) => {
			const v = structuredClone(c);
			v.targets = (v.targets as Row[]).map((t) => ({ elementId: t.elementId, label: t.label, line: t.line, endLine: t.endLine, runtime: !!t.runtime }));
			return v;
		};
		/** The content library: the real Rust code in preview-devserver, on a folder of this test's own. */
		const lib = async (cmd: string, args: Row = {}) => {
			const r = await fetch('http://127.0.0.1:4310/api/library', {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify({ ns: state.libNs, cmd, args })
			});
			const out = await r.json();
			if (!r.ok) throw { kind: 'invalid', message: out.error ?? r.statusText };
			return out;
		};
		const systems = async () => ((await lib('dsList')) as Row[]).filter((d) => d.id !== 'design-system');
		const refOf = (p: Row) => ({ id: p.id, name: p.name, kind: p.kind, updatedAt: p.updatedAt });
		const live = () => state.projects.filter((p) => !p.trashedAt);
		/** Serve a project's files at /p/<id>/ so the preview shows them. */
		const materialize = (pid: string) => lib('materialize', { id: pid, files: state.repos[pid].files });
		const libraryHandlers: Record<string, (a: Row) => Promise<unknown>> = {
			library_list: async () => {
				const l = await lib('list');
				return {
					skills: l.skills,
					templates: l.templates,
					craft: (l.craft as Row[]).map((g) => ({ guide: g, enabled: state.craft ? state.craft.includes(g.id as string) : !!g.defaultOn })),
					folder: '~/Library/Application Support/com.kiln.app/library'
				};
			},
			library_skill: async (a) => {
				const d = await lib('skill', { id: a.id });
				if (!d.skill) throw { kind: 'notFound', message: `skill ${a.id}` };
				return { doc: d.doc, files: d.files, folder: d.folder };
			},
			library_template: async (a) => {
				const d = await lib('template', { id: a.id });
				if (!d.template) throw { kind: 'notFound', message: `template ${a.id}` };
				return { doc: d.doc, files: d.files, folder: null };
			},
			library_craft_text: (a) => lib('craftText', { id: a.id }),
			library_set_craft: async (a) => ((state.craft = a.ids as string[]), null),
			library_check_skill: (a) => lib('checkSkill', { path: a.path }),
			library_import_skill: (a) => lib('importSkill', { path: a.path }),
			library_write_skill: (a) => lib('writeSkill', { input: a.input }),
			library_delete_skill: async () => null,
			library_reveal: async () => null,
			project_set_skill: async (a) => {
				const p = proj(a.projectId);
				p.skillId = a.skillId ?? null;
				return a.skillId ? (await lib('skill', { id: a.skillId })).skill : null;
			},
			list_design_systems: async () => {
				const used: Record<string, number> = {};
				for (const p of live()) if (p.designSystemId) used[p.designSystemId as string] = (used[p.designSystemId as string] ?? 0) + 1;
				return { items: await systems(), defaultId: state.defaultDs, used };
			},
			ds_detail: async (a) => {
				const d = await lib('dsDetail', { id: a.id });
				if (!d.system) throw { kind: 'notFound', message: `design system ${a.id}` };
				const draft = live().find((p) => p.dsDraft === a.id);
				return { ...d, usedBy: live().filter((p) => p.designSystemId === a.id).map(refOf), draft: draft ? refOf(draft) : null };
			},
			ds_check: (a) => lib('dsCheck', { path: a.path }),
			ds_import: (a) => lib('dsImport', { path: a.path, name: a.name }),
			ds_delete: async () => null,
			ds_draft: async (a) => {
				const input = a.input as Row;
				const name = String(input.name ?? '').trim();
				if (!name) throw { kind: 'invalid', message: 'Give the design system a name.' };
				const all = await systems();
				const editing = all.find((d) => d.id === input.editId);
				const base = editing ?? all.find((d) => d.id === input.baseId);
				const target = editing && !editing.builtin ? (editing.id as string) : ((await lib('dsNewId', { name })) as string);
				const files: Record<string, string> = await lib('templateFiles', { id: 'design-system' });
				if (base) {
					const contents: Record<string, string> = await lib('dsContents', { id: base.id });
					delete contents['manifest.json'];
					Object.assign(files, contents);
				} else {
					files['tokens.css'] = await lib('dsFile', { id: 'editorial', name: 'tokens.css' });
					files['DESIGN.md'] = `# ${name}\n\n(The agent writes this guide.)\n`;
				}
				const brief = String(input.brief ?? '').trim();
				const request = editing
					? `Revise the ${editing.name} design system${brief ? `: ${brief}` : '.'}`
					: `Create the ${name} design system.${brief ? ` ${brief}` : ''}`;
				const p = newProject({ name: `${name} (design system)`, kind: 'prototype', brief: request, designSystemId: null, skillId: 'design-system-author', dsDraft: target, files });
				p.designSystemId = null;
				await materialize(p.id as string);
				return info(p);
			},
			ds_save: async (a) => {
				const p = proj(a.projectId);
				if (!p.dsDraft) throw { kind: 'invalid', message: "This project doesn't draft a design system." };
				return lib('dsSave', { id: p.dsDraft, name: String(p.name).replace(/ \(design system\)$/, ''), files: state.repos[p.id as string].files });
			},
			// Projects started from a library template get its real files and the system's tokens.
			create_project: async (a) => {
				const input = a.input as Row;
				const tid = (input.templateId as string | null) ?? (input.kind === 'deck' ? 'deck' : null);
				if (!tid) return info(newProject(input));
				const t = (await lib('template', { id: tid })).template as Row | null;
				const kind = (t?.kind as string) ?? (input.kind as string);
				const name = (input.name as string) || titleOf(input.brief as string, kind);
				const files: Record<string, string> = {};
				for (const [k, v] of Object.entries((await lib('templateFiles', { id: tid })) as Record<string, string>)) files[k] = v.replaceAll('{{title}}', name);
				const tokens = await lib('dsFile', { id: input.designSystemId ?? state.defaultDs, name: 'tokens.css' });
				if (tokens) files['tokens.css'] = tokens;
				const p = newProject({ ...input, kind, name, files });
				await materialize(p.id as string);
				return info(p);
			},
			open_project: async (a) => {
				const o = handlers.open_project(a) as Row;
				const p = proj(a.id);
				const all = await systems();
				o.designSystem = all.find((d) => d.id === p.designSystemId) ?? null;
				o.skill = p.skillId ? (await lib('skill', { id: p.skillId })).skill : null;
				return o;
			}
		};
		const asyncHandlers: Record<string, (a: Row) => Promise<unknown>> = {
			...libraryHandlers,
			// History: revision files go to preview-devserver so /p/<id>/~r/<revision>/ serves them,
			// and diffs come from the real Rust code there.
			history_list: async (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				await Promise.all(r.revs.map((v, i) => post('/api/revision', { projectId: pid, revisionId: `${pid}-r${i}`, files: v.files })));
				return { revisions: r.revs.map((_, i) => revRow(pid, i)).reverse(), head: `${pid}-r${r.head}` };
			},
			history_diff: (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				const before = a.from ? r.revs[revIndex(pid, a.from)].files : {};
				return post('/api/history-diff', { before, after: r.revs[revIndex(pid, a.to)].files });
			},
			history_marks: (a) => {
				const pid = proj(a.id).id as string;
				const r = state.repos[pid];
				const f = a.file as string;
				return post('/api/history-marks', { before: r.revs[revIndex(pid, a.from)].files[f] ?? '', after: r.revs[revIndex(pid, a.to)].files[f] ?? '' });
			},
			preview_element_map: (a) => devserver('/api/elements', { projectId: a.projectId, file: a.file }),
			preview_element_html: (a) => devserver('/api/element', { projectId: a.projectId, file: a.file, elementId: a.elementId }),
			preview_style_targets: (a) => devserver('/api/style-targets', { projectId: a.projectId, file: a.file, elementId: a.elementId }),
			preview_edit_element: (a) => post('/api/edit-element', { projectId: a.projectId, file: a.file, elementId: a.elementId, edit: a.edit, baseHash: a.baseHash }),
			preview_edit_text: (a) => post('/api/edit-text', { projectId: a.projectId, file: a.file, elementId: a.elementId, text: a.text, baseHash: a.baseHash }),
			// A linked project's files are on disk (manual edits change them there).
			read_project_file: async (a) => {
				if (linked && a.id === linked.id) return devserver('/api/file', { projectId: a.id, file: a.path });
				return handlers.read_project_file(a);
			},
			// ---- Animate: motion.json and its plan, from preview-devserver (the real Rust code) ----
			motion_state: async (a) => {
				if (linked && a.id === linked.id) return devserver('/api/motion-state', { projectId: a.id });
				return { spec: { version: 1, scenes: [] }, errors: [], plan: { scenes: [] }, perf: { tracks: [], warnings: [] }, custom: [], css: '', js: '' };
			},
			motion_write: async (a) => {
				if (!(linked && a.id === linked.id)) throw { kind: 'invalid', message: 'Animate needs a linked project in tests' };
				const out = (await post('/api/motion-write', { projectId: a.id, spec: a.spec, regenerate: a.regenerate })) as Row;
				state.motionWrites.push({ label: a.label, spec: a.spec, changed: out.changed });
				return out;
			},
			// ---- comments: anchors come from preview-devserver (the real Rust code) ----
			async comments_list(a) {
				const pid = a.projectId as string;
				const list = (state.comments[pid] ??= []);
				if (linked && pid === linked.id) {
					for (const file of new Set(list.map((c) => c.file as string))) {
						const owners: [Row, Row][] = [];
						for (const c of list.filter((x) => x.file === file)) for (const t of c.targets as Row[]) if (t.anchor) owners.push([c, t]);
						const found = (await post('/api/locate', { projectId: pid, file, anchors: owners.map(([, t]) => t.anchor) })) as (Row | null)[];
						owners.forEach(([, t], i) => {
							const hit = found[i];
							if (hit) Object.assign(t, { anchor: hit.anchor, elementId: (hit.at as Row).id, line: (hit.at as Row).line, endLine: (hit.at as Row).endLine, label: t.runtime ? t.label : (hit.at as Row).label });
							else Object.assign(t, { elementId: null, line: null, endLine: null });
						});
						for (const c of list.filter((x) => x.file === file)) {
							const ts = c.targets as Row[];
							const anchored = ts.some((t) => t.anchor);
							const present = ts.some((t) => t.elementId);
							if (anchored && !present && ['open', 'sent', 'review'].includes(c.status as string)) Object.assign(c, { status: 'orphaned', note: 'Its element was removed.' });
							else if (c.status === 'orphaned' && present) Object.assign(c, { status: 'open', note: null });
						}
					}
				}
				return list.map(commentView);
			},
			async comment_add(a) {
				const pid = a.projectId as string;
				const req = a.comment as Row;
				const list = (state.comments[pid] ??= []);
				const ids = (req.targets as Row[]).map((t) => t.elementId as string);
				let targets: Row[];
				if (!ids.length) {
					targets = [];
				} else if (linked && pid === linked.id) {
					const got = (await post('/api/anchor', { projectId: pid, file: req.file, elementIds: ids })) as Row[];
					targets = got.map((g) => ({ elementId: (g.at as Row).id, label: (g.at as Row).label, line: (g.at as Row).line, endLine: (g.at as Row).endLine, runtime: false, anchor: g.anchor }));
				} else {
					targets = ids.map((i) => ({ elementId: i, label: i, line: null, endLine: null, runtime: false, anchor: null }));
				}
				const c: Row = { id: id(), n: Math.max(0, ...list.map((x) => x.n as number)) + 1, file: req.file, body: String(req.body).trim(), quote: req.quote ?? null, targets, status: 'open', runId: null, note: null, motion: req.motion ?? null, createdAt: now(), updatedAt: now() };
				list.push(c);
				return commentView(c);
			},
			async comment_update(a) {
				const c = Object.values(state.comments).flat().find((x) => x.id === a.id)!;
				if (a.body != null) c.body = a.body;
				if (a.status != null) Object.assign(c, { status: a.status, note: null });
				c.updatedAt = now();
				return commentView(c);
			},
			async comment_delete(a) {
				for (const pid of Object.keys(state.comments)) state.comments[pid] = state.comments[pid].filter((x) => x.id !== a.id);
				return null;
			},
			async preview_snapshot() {
				return null;
			},
			async compact_chat(a) {
				await sleep(250);
				return compactNow(proj(a.projectId).id as string, false);
			},
			/** A scripted run: a sentence, an edit to styles.css, a summary. Stops when cancelled. */
			async agent_send(a) {
				const pid = proj(a.projectId).id as string;
				const ch = a.onEvent as { id: number };
				const c = chatOf(pid);
				const r = state.repos[pid];
				state.cancelled.delete(`run:${pid}`);
				let n = 0;
				const out = (m: unknown) => send(ch, m, n++);
				const req = a.request as Row;
				const sentIds = ((req.comments as Row[] | undefined) ?? []).map((x) => x.id as string);
				const sent = (state.comments[pid] ?? []).filter((x) => sentIds.includes(x.id as string)).sort((x, y) => (x.n as number) - (y.n as number));
				const prompt = (req.prompt as string) || (sent.length ? (sent.length === 1 ? 'Address this comment.' : 'Address these comments.') : '');
				const selection = (req.selection as Row[] | undefined) ?? [];
				const imgs = (req.images as Row[] | undefined) ?? [];
				if (req.keepPin) state.pins[pid] = (req.pin as Row) ?? null;
				const routed = routeOf(pid, { text: prompt, selected: selection.length + sent.length, motionComments: sent.filter((x) => x.motion).length, images: imgs.length, pin: req.pin ?? null, escalated: !!req.escalatedFrom });
				const role = routed.role;
				const modelName = (routed.model?.name as string) ?? 'fake-agent';
				// Auto-compact past the threshold, before the run starts.
				const used = ctxUsed(pid) + state.ctxPerMessage;
				if (state.agentSettings.autoCompact && pct(used, windowOf(pid)) >= state.agentSettings.compactAt && openTurns(pid).length >= 2) {
					out({ type: 'compacting', model: 'fake-mini', percent: pct(used, windowOf(pid)) });
					await sleep(300);
					out({ type: 'compacted', compaction: compactNow(pid, true), error: null });
				}
				const run: Row = { id: id(), projectId: pid, chatId: `chat-${pid}`, status: 'running', modelId: routed.model?.id ?? null, modelName, providerName: 'Fake', steps: 0, promptTokens: 0, completionTokens: 0, baseRevisionId: `${pid}-r${r.head}`, revisionId: null, error: null, limitReason: null, role, routeReason: routed.reason, escalation: null, overwrite: [], startedAt: now(), endedAt: null };
				c.runs.push(run);
				const user = message(pid, run.id as string, 'user', prompt);
				const notes = [
					req.escalatedFrom ? 'Escalated from the Editor' : '',
					selection.length ? `Selected: ${selection.map((x) => x.label).join(' | ')}` : '',
					sent.length ? `Comments: ${sent.map((x) => `#${x.n}`).join(', ')}` : ''
				].filter(Boolean);
				for (const x of sent) Object.assign(x, { status: 'sent', runId: run.id, note: null });
				user.notice = notes.length ? notes.join('\n') : null;
				user.attachments = imgs.map((x, i) => ({ name: x.name, mime: 'image/png', size: 100, file: `${user.id}-${i}.png` }));
				out({ type: 'runStarted', run: structuredClone(run), message: structuredClone(user) });
				const stamp = (m: Row, r: string, model: string) => Object.assign(m, { agentRole: r, model });
				if (routed.vision) {
					out({ type: 'phase', role: 'vision', model: routed.vision.name, provider: 'Fake', step: 'vision' });
					await sleep(150);
					out({ type: 'message', message: stamp(message(pid, run.id as string, 'assistant', 'A pricing table with **three** columns.'), 'vision', routed.vision.name as string) });
				}
				out({ type: 'phase', role, model: modelName, provider: 'Fake', step: 'act' });
				if (role === 'editor' && prompt.includes('[escalate]')) {
					const m = stamp(message(pid, run.id as string, 'assistant', ''), 'editor', modelName);
					out({ type: 'message', message: m });
					const t: Row = { id: id(), runId: run.id, messageId: m.id, callId: 'esc', name: 'request_escalation', args: '{}', status: 'ok', summary: 'Asked for the Design lead', path: null, added: 0, removed: 0, ms: 0, createdAt: now() };
					c.toolCalls.push(t);
					out({ type: 'tool', tool: structuredClone(t) });
					Object.assign(run, { status: 'done', endedAt: now(), steps: 1, escalation: 'This needs a new section and layout changes across the page.' });
					out({ type: 'runFinished', run: structuredClone(run), history: historyOf(pid) });
					return structuredClone(run);
				}
				// The plan touches an element the user edited by hand: the run stops and asks.
				if (prompt.includes('[overwrite]') && !req.manualEdits && state.agentSettings.askBeforeOverwrite) {
					const m = stamp(message(pid, run.id as string, 'assistant', "I'll reword the headline."), role, modelName);
					out({ type: 'message', message: m });
					Object.assign(run, { status: 'done', endedAt: now(), steps: 1, overwrite: ['text of h1.title'] });
					out({ type: 'runFinished', run: structuredClone(run), history: historyOf(pid) });
					return structuredClone(run);
				}
				// Comments: the agent reports on each; "[cannot]" in one makes it need review.
				if (sent.length) {
					const m = stamp(message(pid, run.id as string, 'assistant', 'I addressed the comments and only touched the commented elements.'), role, modelName);
					await sleep(200);
					out({ type: 'message', message: m });
					const t: Row = { id: id(), runId: run.id, messageId: m.id, callId: 'rep', name: 'report_comments', args: '{}', status: 'ok', summary: `Resolved ${sent.filter((x) => !String(x.body).includes('[cannot]')).length} of ${sent.length} comments`, path: null, added: 0, removed: 0, ms: 0, createdAt: now() };
					c.toolCalls.push(t);
					out({ type: 'tool', tool: structuredClone(t) });
					for (const x of sent)
						Object.assign(x, String(x.body).includes('[cannot]') ? { status: 'review', note: "That needs a photo the project doesn't have." } : { status: 'resolved', note: null });
					Object.assign(run, { status: 'done', endedAt: now(), steps: 1, promptTokens: 1800, completionTokens: 120 });
					out({ type: 'runFinished', run: structuredClone(run), history: historyOf(pid) });
					return structuredClone(run);
				}
				const stopped = () => state.cancelled.has(`run:${pid}`);
				const finish = (status: string) => {
					let changed = false;
					if (JSON.stringify(r.files) !== JSON.stringify(r.revs[r.head].files)) {
						r.revs = r.revs.slice(0, r.head + 1);
						r.revs.push({ label: 'Tightened spacing', files: { ...r.files }, at: now() });
						r.head = r.revs.length - 1;
						changed = true;
					}
					Object.assign(run, { status, endedAt: now(), promptTokens: 2400, completionTokens: 180, revisionId: changed ? `${pid}-r${r.head}` : null });
					for (const [pt, ct, retries] of [[1300, 60, 0], [1100, 120, 1]])
						state.usage.unshift({ id: state.usage.length + 1, at: now(), projectId: pid, chatId: `chat-${pid}`, messageId: null, runId: run.id, role, purpose: 'agent', providerId: 'p', providerName: 'Fake', model: modelName, promptTokens: pt, completionTokens: ct, cachedTokens: 200, reasoningTokens: null, estimated: false, ttftMs: 150, latencyMs: 900, status: 'ok', httpStatus: 200, errorCode: null, retries, costUsd: null });
					out({ type: 'runFinished', run: structuredClone(run), history: historyOf(pid) });
					return structuredClone(run);
				};
				const stream = async (text: string) => {
					for (const w of text.split(/(?<= )/)) {
						if (stopped()) return false;
						await sleep(60);
						out({ type: 'agent', event: { type: 'textDelta', text: w } });
					}
					return true;
				};
				run.steps = 1;
				out({ type: 'agent', event: { type: 'stepStarted', step: 1 } });
				if (!(await stream("I'll tighten the spacing in styles.css. "))) return finish('cancelled');
				out({ type: 'agent', event: { type: 'toolPending', index: 0, name: 'edit_file', path: 'styles.css' } });
				await sleep(300);
				if (stopped()) return finish('cancelled');
				const m1 = stamp(message(pid, run.id as string, 'assistant', "I'll tighten the spacing in styles.css."), role, modelName);
				out({ type: 'message', message: m1 });
				const tool: Row = { id: id(), runId: run.id, messageId: m1.id, callId: 'call_1', name: 'edit_file', args: '{}', status: 'running', summary: '', path: 'styles.css', added: 0, removed: 0, ms: 0, createdAt: now() };
				c.toolCalls.push(tool);
				out({ type: 'tool', tool: structuredClone(tool) });
				r.files['styles.css'] = (r.files['styles.css'] ?? '') + '\n.hero { padding: 32px 24px; }\n';
				Object.assign(tool, { status: 'ok', summary: 'Edited styles.css', added: 1, removed: 0, ms: 3 });
				out({ type: 'tool', tool: structuredClone(tool) });
				out({ type: 'agent', event: { type: 'filesChanged', paths: ['styles.css'] } });
				run.steps = 2;
				out({ type: 'agent', event: { type: 'stepStarted', step: 2 } });
				if (!(await stream('Done. The hero now has **tighter** padding on small screens.'))) return finish('cancelled');
				out({ type: 'message', message: stamp(message(pid, run.id as string, 'assistant', 'Done. The hero now has **tighter** padding on small screens.'), role, modelName) });
				out({ type: 'agent', event: { type: 'usage', promptTokens: 2400, completionTokens: 180 } });
				const result = finish('done');
				if (c.title === 'Chat') c.title = 'Tighter hero spacing';
				out({ type: 'named', chatTitle: c.title, revisionLabel: 'Tightened spacing' });
				return result;
			},
			async test_provider(a) {
				const p = state.providers.find((x) => x.id === a.id)!;
				const ch = a.onCheck as { id: number };
				const bad = state.keys.get(p.id as string)?.includes('bad');
				const checks: Row[] = [];
				const push = async (c: Row) => {
					await sleep(120);
					checks.push(c);
					send(ch, c, checks.length - 1);
				};
				if (bad) {
					await push({ kind: 'auth', ok: false, ms: 80, detail: 'the provider rejected the key: Incorrect API key provided.' });
				} else {
					await push({ kind: 'auth', ok: true, ms: 40, detail: 'Connected · 3 models listed' });
					if (p.kind !== 'azure') for (const n of ['fake-gpt', 'fake-mini', 'text-embedding-3-small']) addModel(p.id as string, n, 'discovered');
					await push({ kind: 'stream', ok: true, ms: 310, detail: 'Streaming works · first token 120 ms · usage reported' });
					await push({ kind: 'tools', ok: true, ms: 280, detail: 'Tool calling works' });
					await push({ kind: 'vision', ok: true, ms: 400, detail: 'Vision works' });
				}
				const ok = !bad;
				p.lastTest = { at: now(), ok, ms: 900, error: ok ? null : checks[0].detail };
				let model: Row | null = null;
				if (ok) {
					const name = (a.model as string | null) ?? 'fake-gpt';
					model = addModel(p.id as string, name, 'manual');
					Object.assign(model, { toolsDetected: true, visionDetected: true, streamUsage: true, lastTestedAt: now() });
					logUsage(p, name, 'test', 'ok');
				}
				return structuredClone({ ok, model, checks, provider: p, models: state.models.filter((m) => m.providerId === p.id) });
			},
			async chat_send(a) {
				const m = state.models.find((x) => x.id === a.modelId)!;
				const p = state.providers.find((x) => x.id === m.providerId)!;
				const ch = a.onEvent as { id: number };
				const words = 'This is a streamed reply from the fake backend, long enough to stop halfway through if you want to.'.split(' ');
				let text = '';
				let i = 0;
				for (const w of words) {
					if (state.cancelled.has(a.requestId as string)) {
						const usage = logUsage(p, m.name as string, 'chat', 'cancelled');
						return { completion: { text, reasoning: '', toolCalls: [], finishReason: null, usage: null }, error: { kind: 'cancelled' }, usage };
					}
					await sleep(90);
					const t = (i ? ' ' : '') + w;
					text += t;
					send(ch, { type: 'textDelta', text: t }, i++);
				}
				const usage = logUsage(p, m.name as string, 'chat', 'ok');
				return { completion: { text, reasoning: '', toolCalls: [], finishReason: 'stop', usage: null }, error: null, usage };
			}
		};

		(window as unknown as { isTauri: boolean }).isTauri = true;
		(window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: unknown }).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
		(window as unknown as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {
			metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
			transformCallback(cb: (m: unknown) => void) {
				const n = nextCb++;
				callbacks.set(n, cb);
				return n;
			},
			unregisterCallback(n: number) {
				callbacks.delete(n);
			},
			convertFileSrc: (p: string) => p,
			async invoke(cmd: string, args: Row = {}) {
				state.calls.push({ cmd, args: JSON.parse(JSON.stringify(args)) });
				try {
					if (asyncHandlers[cmd]) return await asyncHandlers[cmd](args);
					if (handlers[cmd]) return handlers[cmd](args);
				} finally {
					persist();
				}
				throw { kind: 'internal', message: `fake backend: no command ${cmd}` };
			}
		};
	}, { onboarded: opts.onboarded ?? false, seedProjects: opts.seedProjects ?? false, agentModel: opts.agentModel ?? false, linked: opts.linked ?? null, seedUsage: opts.seedUsage ?? false });
}
