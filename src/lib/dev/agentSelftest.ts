/**
 * Debug-only agent self-test: `KILN_DEV_SELFTEST=agent:http://127.0.0.1:4320 npm run tauri dev`
 * with mockllm running. Drives the real Studio chat against the scripted
 * `mock-agent` model: build from a brief, an edit_file change, cancel mid-run,
 * undo a run, the Utility title/label, roles, compaction and a Motion run. Logs to the app log (`SELFTEST …`).
 */
import { goto } from '$app/navigation';
import { agentSend, chatTranscript, type ChatEvent, type SendRequest } from '#lib/ipc/agent.ts';
import { commands } from '#lib/ipc/bindings.ts';
import { addModel, appSettings, deleteProvider, saveProvider, setDefaultModel, updateModel, usageRecent, type ModelRow } from '#lib/ipc/llm.ts';
import { roleSettings, routeMessage, setRoleModel, setRouting, type AgentRole, type Routing } from '#lib/ipc/roles.ts';
import { previewApi } from '#lib/ipc/preview.ts';
import { agentSettings, chatContext, chatUsage, compactChat, setAgentSettings, undoCompaction } from '#lib/ipc/context.ts';
import { createProject, projectHistory, readFile } from '#lib/ipc/projects.ts';

type StudioEvent = { type: string; [k: string]: unknown };

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function until<T>(what: string, fn: () => T | null | undefined | false | Promise<T | null | undefined | false>, ms = 10_000): Promise<T> {
	const end = performance.now() + ms;
	for (;;) {
		const v = await fn();
		if (v) return v;
		if (performance.now() > end) throw new Error(`timed out waiting for ${what}`);
		await sleep(50);
	}
}

/** Collects Studio events from now on. */
function recorder() {
	const seen: StudioEvent[] = [];
	const on = (e: Event) => seen.push((e as CustomEvent<StudioEvent>).detail);
	window.addEventListener('kiln:studio', on);
	return {
		seen,
		clear: () => seen.splice(0),
		stop: () => window.removeEventListener('kiln:studio', on),
		wait: (what: string, pred: (e: StudioEvent) => boolean, ms = 20_000) => until(what, () => seen.find(pred), ms)
	};
}

async function type(text: string) {
	const ta = await until('composer', () => document.querySelector<HTMLTextAreaElement>('.composer textarea:not([disabled])'));
	ta.value = text;
	ta.dispatchEvent(new Event('input', { bubbles: true }));
	const send = await until('send button', () => document.querySelector<HTMLButtonElement>('.composer button.send:not(.stop):not([disabled])'));
	send.click();
}

const tools = (seen: StudioEvent[]) => seen.filter((e) => e.type === 'agent-tool').map((e) => `${e.name}:${e.status}${e.path ? `:${e.path}` : ''}`);

export async function runAgentSelftest(base: string, log: (ok: boolean, text: string) => void): Promise<boolean> {
	const expect = (cond: boolean, text: string) => {
		log(cond, text);
		if (!cond) throw new Error(text);
	};
	const rec = recorder();
	let providerId: string | null = null;
	const previousDefault = (await appSettings()).defaultModelId;
	const previousRoles = await roleSettings();
	const previousAgent = await agentSettings();
	try {
		const p = await saveProvider({ kind: 'openai', name: 'Selftest agent mock', baseUrl: `${base}/v1`, azureV1Route: false, headers: [], allowPrivateNetwork: true, apiKey: 'sk-mock' });
		providerId = p.id;
		const model = await addModel(p.id, 'mock-agent');
		await setDefaultModel(model.id);
		// Roles: the lead can't read images; a cheaper Editor; a Vision model.
		const patch = (m: ModelRow, tools: boolean, vision: boolean) =>
			updateModel(m.id, { toolsOverride: tools, visionOverride: vision, contextWindow: 200_000, maxOutput: null, tokenParam: 'max_tokens', priceIn: null, priceOut: null, priceCached: null });
		await patch(model, true, false);
		const mini = await addModel(p.id, 'mock-agent-mini');
		await patch(mini, true, false);
		const eyes = await addModel(p.id, 'mock-agent-vision');
		await patch(eyes, true, true);
		for (const r of ['lead', 'editor', 'vision', 'motion', 'utility'] as AgentRole[]) await setRoleModel(null, r, null);
		await setRoleModel(null, 'editor', mini.id);
		await setRoleModel(null, 'vision', eyes.id);
		await setRouting({ ...previousRoles.routing, escalate: true, editorMaxFiles: 2, editorMaxLines: 120, planApply: false, visionPrepass: true });
		log(true, 'mock-agent is the default model (Design lead); Editor mock-agent-mini; Vision mock-agent-vision');

		// 1. Build from a brief: the Studio sends it on open.
		const info = await createProject({ kind: 'landing', designSystemId: 'mono', brief: 'A landing page for a coffee roaster' });
		const id = info.project.id;
		localStorage.setItem('kiln.studio.layout', JSON.stringify({ view: 'split', viewport: 1280, zoom: 'fit' }));
		await goto(`/studio/${id}`);
		const t0 = performance.now();
		const built = await rec.wait('build run', (e) => e.type === 'agent-run' && e.phase === 'finished');
		expect(built.status === 'done', `build run: ${built.status} in ${built.steps} steps, ${Math.round(performance.now() - t0)} ms`);
		expect(
			tools(rec.seen).join(' ') === 'read_design_system:ok write_file:ok:index.html write_file:ok:styles.css',
			`tools: ${tools(rec.seen).join(', ')}`
		);
		const files = rec.seen.filter((e) => e.type === 'agent-files').flatMap((e) => e.paths as string[]);
		expect(files.join(',') === 'index.html,styles.css', `preview told about ${files.join(', ')}`);
		expect((await readFile(id, 'index.html')).text.includes('Ember &amp; Oak'), 'index.html on disk is the new page');
		const named = await rec.wait('names', (e) => e.type === 'agent-named');
		expect(named.chatTitle === 'Coffee roaster landing' && named.revisionLabel === 'Built landing page', `Utility named chat “${named.chatTitle}”, revision “${named.revisionLabel}”`);
		const h1 = await projectHistory(id);
		expect(h1.undoLabel === 'Built landing page', `undo label: “${h1.undoLabel}”`);
		await until('tool rows in the chat', () => document.querySelectorAll('.toolcall').length === 3);
		const diffs = [...document.querySelectorAll('.toolcall')].map((r) => r.textContent?.replace(/\s+/g, ' ').trim());
		log(true, `chat rows: ${diffs.join(' | ')}`);

		// 2. A small change goes through edit_file.
		rec.clear();
		await type('Add a Journal link to the nav');
		const edited = await rec.wait('journal run', (e) => e.type === 'agent-run' && e.phase === 'finished');
		expect(edited.status === 'done', `journal run: ${edited.status}`);
		const edit = rec.seen.find((e) => e.type === 'agent-tool' && e.name === 'edit_file');
		expect(!!edit && edit.status === 'ok' && edit.added === 1 && edit.removed === 0, `edit_file index.html +${edit?.added} −${edit?.removed}`);
		const withJournal = (await readFile(id, 'index.html')).text;
		expect(withJournal.includes('<a href="#journal">Journal</a>'), 'Journal link is in index.html');
		await rec.wait('journal label', (e) => e.type === 'agent-named');

		// 3. Cancel mid-run, while styles.css is streaming in.
		rec.clear();
		await type('Rebuild the page from scratch [slow]');
		await rec.wait('index.html written', (e) => e.type === 'agent-tool' && e.name === 'write_file' && e.path === 'index.html', 30_000);
		const stop = await until('stop button', () => document.querySelector<HTMLButtonElement>('.composer button.send.stop'));
		await sleep(300);
		stop.click();
		const cancelled = await rec.wait('cancelled run', (e) => e.type === 'agent-run' && e.phase === 'finished');
		expect(cancelled.status === 'cancelled', `stopped run: ${cancelled.status}`);
		const afterCancel = (await readFile(id, 'index.html')).text;
		expect(!afterCancel.includes('Journal'), 'index.html has the rebuilt page (no Journal)');
		const t = await chatTranscript(id);
		const run = t.runs.at(-1)!;
		expect(run.status === 'cancelled' && !!run.revisionId, 'cancelled run saved with its revision');
		expect(!t.toolCalls.some((c) => c.status === 'running'), 'no tool call left running');
		const h3 = await projectHistory(id);
		expect(h3.head?.id === run.revisionId, `HEAD is the cancelled run's revision (“${h3.undoLabel}”)`);

		// 4. Undo that run from its message.
		rec.clear();
		const undoBtn = await until('undo button', () =>
			[...document.querySelectorAll<HTMLButtonElement>('.run-foot button:not([disabled])')].filter((b) => b.textContent?.includes('Undo')).at(-1)
		);
		undoBtn.click();
		const undone = await rec.wait('undo', (e) => e.type === 'agent-undo');
		expect((undone.changed as string[]).includes('index.html'), `undo run changed ${(undone.changed as string[]).join(', ')}`);
		expect((await readFile(id, 'index.html')).text === withJournal, 'index.html is back to the Journal version');

		// 5. The conversation continues after the cancel (history stays valid).
		rec.clear();
		await type('Add a Journal link to the footer too');
		const after = await rec.wait('run after cancel', (e) => e.type === 'agent-run' && e.phase === 'finished');
		expect(after.status === 'done', `next run after cancel: ${after.status}`);

		// 7. Model roles (M5). Route previews first.
		const toEditor = await routeMessage(id, { text: 'Make the title shorter', selected: 1, comments: 0, images: 0, pin: null, escalated: false });
		expect(toEditor.role === 'editor' && toEditor.model?.name === 'mock-agent-mini' && toEditor.reason === '1 selected element', `route: 1 selected element → ${toEditor.role} · ${toEditor.model?.name} (${toEditor.reason})`);
		const toLead = await routeMessage(id, { text: 'Redesign the hero', selected: 1, comments: 0, images: 0, pin: null, escalated: false });
		expect(toLead.role === 'lead' && toLead.reason === 'page-wide change', `route: “Redesign the hero” → ${toLead.role} (${toLead.reason})`);
		const withImage = await routeMessage(id, { text: 'like this', selected: 0, comments: 0, images: 1, pin: null, escalated: false });
		expect(withImage.vision?.name === 'mock-agent-vision', `route: image to a model without vision → Vision pre-pass with ${withImage.vision?.name}`);

		const sendDirect = async (req: SendRequest) => {
			const events: ChatEvent[] = [];
			const run = await agentSend(id, req, (e) => events.push(e));
			return { run, events };
		};
		const map = await previewApi().elementMap(id, 'index.html');
		const title = map.elements.find((e) => e.tag === 'h1');
		const card = map.elements.find((e) => e.classes.includes('card'));
		expect(!!title && !!card, `element map: h1 ${title?.id}, card ${card?.id}`);
		const sel = (e: NonNullable<typeof title>) => ({ file: 'index.html', elementId: e.id, label: `${e.tag}.${e.classes[0] ?? ''} · index.html:${e.line}` });

		// One selected element → the Editor, with the element's source in its prompt.
		const ed = await sendDirect({ prompt: 'Make the title shorter', selection: [sel(title!)] });
		expect(ed.run.role === 'editor' && ed.run.modelName === 'mock-agent-mini' && ed.run.status === 'done', `selected h1 → ${ed.run.role} · ${ed.run.modelName} · ${ed.run.status} (${ed.run.routeReason})`);
		expect((await readFile(id, 'index.html')).text.includes('>Roasted on Tuesdays.</h1>'), 'the Editor shortened the title with edit_file');
		const edMsgs = ed.events.filter((e) => e.type === 'message').map((e) => (e.type === 'message' ? e.message.agentRole : null));
		expect(edMsgs.length > 0 && edMsgs.every((r) => r === 'editor'), `Editor messages carry the role (${edMsgs.join(', ')})`);

		// An image sent to a model without vision: a Vision sub-step first.
		const png = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
		const vis = await sendDirect({ prompt: 'Add pricing like in this screenshot', images: [{ name: 'pricing.png', dataUrl: png }] });
		const phases = vis.events.filter((e) => e.type === 'phase').map((e) => (e.type === 'phase' ? `${e.step}:${e.role}:${e.model}` : ''));
		expect(phases.join(' ') === 'vision:vision:mock-agent-vision act:lead:mock-agent', `phases: ${phases.join(' → ')}`);
		const vmsg = vis.events.find((e) => e.type === 'message' && e.message.agentRole === 'vision');
		expect(!!vmsg && vmsg.type === 'message' && vmsg.message.text.includes('pricing table'), 'Vision described the image');
		expect(vis.run.status === 'done', `then the Design lead ran: ${vis.run.status}`);
		const tv = await chatTranscript(id);
		const userWithImage = tv.messages.find((m) => m.runId === vis.run.id && m.role === 'user');
		expect(userWithImage?.attachments[0]?.name === 'pricing.png', `image saved with the message (${userWithImage?.attachments[0]?.file})`);

		// The Editor going past its scope stops before writing, and offers the Design lead.
		const stylesBefore = (await readFile(id, 'styles.css')).text;
		const over = await sendDirect({ prompt: 'Make this card match the hero [overreach]', selection: [sel(card!)] });
		expect(over.run.role === 'editor' && !!over.run.escalation, `Editor stopped: ${over.run.escalation}`);
		expect((await readFile(id, 'styles.css')).text === stylesBefore, 'styles.css untouched by the stopped write');
		const esc = await sendDirect({ prompt: 'Make this card match the hero [overreach]', escalatedFrom: over.run.id });
		expect(esc.run.role === 'lead' && esc.run.routeReason === 'escalated from the Editor' && esc.run.status === 'done', `escalated → ${esc.run.role} · ${esc.run.modelName} (${esc.run.routeReason})`);

		// Plan with the Design lead, apply with the Editor.
		const pa = await sendDirect({ prompt: 'Add a Journal link to the nav', planApply: true });
		const paPhases = pa.events.filter((e) => e.type === 'phase').map((e) => (e.type === 'phase' ? `${e.step}:${e.role}` : ''));
		expect(paPhases.join(' ') === 'plan:lead act:editor', `plan-then-apply phases: ${paPhases.join(' → ')}`);
		expect(pa.run.role === 'editor' && pa.run.modelName === 'mock-agent-mini' && pa.run.status === 'done', `applied by ${pa.run.role} · ${pa.run.modelName}`);
		const planMsg = pa.events.find((e) => e.type === 'message' && e.message.agentRole === 'lead' && e.message.text.startsWith('1.'));
		expect(!!planMsg, 'the Design lead wrote a numbered plan');
		expect(pa.events.some((e) => e.type === 'tool' && e.tool.name === 'edit_file' && e.tool.status === 'ok'), 'the Editor applied it with edit_file');

		// 6. Usage rows carry the run.
		const usage = await usageRecent({ limit: 100 });
		const agentRows = usage.filter((u) => u.purpose === 'agent' && u.projectId === id);
		expect(agentRows.length >= 9 && agentRows.every((u) => !!u.runId), `${agentRows.length} agent calls logged with their run`);
		expect(usage.some((u) => u.purpose === 'title' && u.projectId === id) && usage.some((u) => u.purpose === 'label' && u.projectId === id), 'Utility title and label calls logged');
		const byRole = (r: string) => agentRows.filter((u) => u.role === r).length;
		expect(byRole('editor') > 0 && byRole('vision') === 1 && byRole('lead') > 0, `usage by role: lead ${byRole('lead')}, editor ${byRole('editor')}, vision ${byRole('vision')}`);
		// 8. Context meter, compaction, chat usage (M6).
		const lead = model;
		const setWindow = (m: ModelRow, w: number) =>
			updateModel(m.id, { toolsOverride: true, visionOverride: false, contextWindow: w, maxOutput: null, tokenParam: 'max_tokens', priceIn: null, priceOut: null, priceCached: null });
		await setAgentSettings({ ...previousAgent, autoCompact: true, compactAt: 50, keepTurns: 1 });
		const c0 = await chatContext(id, { text: 'Add a Journal link to the nav', selection: [], images: 0, pin: null, escalated: false });
		if (!c0) throw new Error('no context info');
		const p0 = c0.parts;
		expect(c0.used > 1000 && c0.window === 200_000 && c0.role === 'lead', `meter: ${c0.used} tokens = ${c0.percent}% of ${c0.model?.name}'s ${c0.window}`);
		expect(c0.used === p0.system + p0.designSystem + p0.files + p0.history + p0.attachments && p0.system > 0 && p0.history > 0, `breakdown: system ${p0.system}, design ${p0.designSystem}, files ${p0.files}, history ${p0.history}, reserve ${p0.reserve}`);
		expect(c0.calibrated, 'calibrated with the usage mockllm reported');
		// A smaller window for the Design lead: the same tokens are a bigger share (CX-3).
		await setWindow(lead, Math.ceil(c0.used / 0.6));
		const c1 = await chatContext(id, { text: 'Add a Journal link to the nav', selection: [], images: 0, pin: null, escalated: false });
		const edShare = c1?.others.find((o) => o.role === 'editor');
		expect(!!c1 && (c1.percent ?? 0) >= 55 && !!edShare && (edShare.percent ?? 100) < 50, `smaller lead window: ${c1?.percent}% (the Editor's 200k: ${edShare?.percent}%)`);
		// Past the 50% threshold: the next message compacts first (CX-5).
		const tBefore = await chatTranscript(id);
		const ac = await sendDirect({ prompt: 'Add a Journal link to the nav' });
		const compacting = ac.events.find((e) => e.type === 'compacting');
		const compacted = ac.events.find((e) => e.type === 'compacted');
		const row = compacted?.type === 'compacted' ? compacted.compaction : null;
		expect(!!compacting && !!row && row.auto && row.threshold === 50, `auto-compacted at ${row?.threshold}%: ${row?.tokensBefore} → ${row?.tokensAfter} by ${row?.model} (${row?.messages} messages, kept ${row?.keptTurns} turn)`);
		expect(!!row && row.tokensAfter < row.tokensBefore / 2 && row.summary.includes('## Decisions made'), 'the summary is structured and much smaller');
		const order = ac.events.map((e) => e.type).filter((t) => t === 'compacted' || t === 'runStarted');
		expect(order.join(',') === 'compacted,runStarted' && ac.run.status === 'done', `compacted before the run, which finished: ${ac.run.status}`);
		const tAfter = await chatTranscript(id);
		const folded = tAfter.messages.filter((m) => m.compactedBy === row?.id).length;
		expect(folded > 0 && tAfter.compactions.length === 1 && tBefore.messages.length < tAfter.messages.length, `${folded} messages folded; transcript has the compaction`);
		const c2 = await chatContext(id, { text: '', selection: [], images: 0, pin: null, escalated: false });
		expect(!!c2 && c2.compacted && (c2.percent ?? 100) < 50 && !!c2.undo, `after: ${c2?.percent}%, undo ${c2?.undo?.fits ? 'fits' : 'does not fit'} (${c2?.undo?.tokens} tokens)`);
		// Undo needs room: give the lead its window back first (CX-6).
		await setWindow(lead, 200_000);
		const c3 = await chatContext(id, { text: '', selection: [], images: 0, pin: null, escalated: false });
		expect(!!c3?.undo?.fits, 'with a 200k window the full history fits again');
		await undoCompaction(id, row!.id);
		const restored = await chatTranscript(id);
		expect(restored.compactions.length === 0 && restored.messages.every((m) => !m.compactedBy), 'undo put every message back');
		// Compact now (manual), then undo again.
		const manual = await compactChat(id);
		expect(!manual.auto && manual.keptTurns === 1 && manual.tokensAfter < manual.tokensBefore, `Compact now: ${manual.tokensBefore} → ${manual.tokensAfter}`);
		await undoCompaction(id, manual.id);
		// The chat's usage matches the log (TU-3).
		const cu = await chatUsage(id);
		const log100 = (await usageRecent({ limit: 1000, chatId: cu.chat.id })).filter((u) => u.chatId === cu.chat.id);
		const sum = (k: 'promptTokens' | 'completionTokens') => log100.reduce((n, u) => n + (u[k] ?? 0), 0);
		expect(cu.totals.requests === log100.length && cu.totals.promptTokens === sum('promptTokens') && cu.totals.completionTokens === sum('completionTokens'), `chat usage: ${cu.totals.requests} requests, ${cu.totals.promptTokens} in, ${cu.totals.completionTokens} out (matches the log)`);
		const roleSum = cu.totals.byRole.reduce((n, r) => n + r.tokens, 0);
		expect(roleSum === cu.totals.promptTokens + cu.totals.completionTokens && cu.totals.byRole.some((r) => r.role === 'utility'), `by role: ${cu.totals.byRole.map((r) => `${r.role} ${r.tokens}`).join(', ')}`);
		expect(log100.filter((u) => u.purpose === 'compaction').length === 2 && cu.compactions === 0, 'two compaction calls logged; both undone');

		// 9. Motion (M10): a stagger request goes to the Motion role, which writes
		// motion.json; Kiln generates motion.css / motion.js and links them.
		const mo = await sendDirect({ prompt: 'Stagger the feature cards in on scroll', selection: [] });
		const moTools = mo.events.flatMap((e) => (e.type === 'tool' && e.tool.status !== 'running' ? [`${e.tool.name}:${e.tool.status}`] : []));
		expect(mo.run.role === 'motion' && mo.run.status === 'done', `stagger request → ${mo.run.role} (${mo.run.routeReason}) · ${mo.run.status}`);
		expect(moTools.join(' ') === 'read_motion:ok write_motion:ok', `motion tools: ${moTools.join(' ')}`);
		expect((await readFile(id, 'motion.css')).text.includes('.features.km-in > .card { animation: km-bean-cards 500ms'), 'motion.css has the generated stagger');
		expect((await readFile(id, 'index.html')).text.includes('<script src="motion.js" defer></script>'), 'index.html links motion.js');
		const motionRev = await projectHistory(id);
		expect(!!motionRev.undoLabel, `the motion run is a revision (“${motionRev.undoLabel}”)`);

		log(true, `left open for manual checks: ${info.folder}`);
		return true;
	} catch (e) {
		log(false, `stopped: ${(e as Error).message}`);
		return false;
	} finally {
		rec.stop();
		await setDefaultModel(previousDefault ?? null).catch(() => {});
		for (const r of previousRoles.roles) await setRoleModel(null, r.role, r.modelId).catch(() => {});
		await setRouting(previousRoles.routing as Routing).catch(() => {});
		await setAgentSettings(previousAgent).catch(() => {});
		if (providerId) await deleteProvider(providerId).catch(() => {});
		void commands.devLog('SELFTEST agent done');
	}
}
