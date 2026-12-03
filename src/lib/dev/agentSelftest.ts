/**
 * Debug-only agent self-test: `KILN_DEV_SELFTEST=agent:http://127.0.0.1:4320 npm run tauri dev`
 * with mockllm running. Drives the real Studio chat against the scripted
 * `mock-agent` model: build from a brief, an edit_file change, cancel mid-run,
 * undo a run, and the Utility title/label. Logs to the app log (`SELFTEST …`).
 */
import { goto } from '$app/navigation';
import { chatTranscript } from '#lib/ipc/agent.ts';
import { commands } from '#lib/ipc/bindings.ts';
import { addModel, appSettings, deleteProvider, saveProvider, setDefaultModel, usageRecent } from '#lib/ipc/llm.ts';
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
	try {
		const p = await saveProvider({ kind: 'openai', name: 'Selftest agent mock', baseUrl: `${base}/v1`, azureV1Route: false, headers: [], allowPrivateNetwork: true, apiKey: 'sk-mock' });
		providerId = p.id;
		const model = await addModel(p.id, 'mock-agent');
		await setDefaultModel(model.id);
		log(true, 'mock-agent is the default model');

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

		// 6. Usage rows carry the run.
		const usage = await usageRecent({ limit: 100 });
		const agentRows = usage.filter((u) => u.purpose === 'agent' && u.projectId === id);
		expect(agentRows.length >= 9 && agentRows.every((u) => !!u.runId), `${agentRows.length} agent calls logged with their run`);
		expect(usage.some((u) => u.purpose === 'title' && u.projectId === id) && usage.some((u) => u.purpose === 'label' && u.projectId === id), 'Utility title and label calls logged');
		log(true, `left open for manual checks: ${info.folder}`);
		return true;
	} catch (e) {
		log(false, `stopped: ${(e as Error).message}`);
		return false;
	} finally {
		rec.stop();
		await setDefaultModel(previousDefault ?? null).catch(() => {});
		if (providerId) await deleteProvider(providerId).catch(() => {});
		void commands.devLog('SELFTEST agent done');
	}
}
