/**
 * Debug-only projects self-test: `KILN_DEV_SELFTEST=projects:<export dir> npm run tauri dev`.
 * Drives the real Studio in the app's webview — create from template, edit CSS
 * in the code view, undo/redo, exports, rename/duplicate/trash — and logs each
 * step to the app log (`kiln::ui`, lines starting with `SELFTEST`).
 */
import { goto } from '$app/navigation';
import { EditorView } from '@codemirror/view';
import { commands } from '#lib/ipc/bindings.ts';
import {
	createProject,
	duplicateProject,
	exportHtml,
	exportZip,
	listProjects,
	projectHistory,
	readFile,
	renameProject,
	trashProject
} from '#lib/ipc/projects.ts';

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

/** Resolves with the next Studio event matching `pred`. */
function nextEvent(pred: (e: StudioEvent) => boolean, ms = 5000): Promise<StudioEvent> {
	return new Promise((resolve, reject) => {
		const on = (e: Event) => {
			const d = (e as CustomEvent<StudioEvent>).detail;
			if (pred(d)) {
				window.removeEventListener('kiln:studio', on);
				clearTimeout(t);
				resolve(d);
			}
		};
		const t = setTimeout(() => {
			window.removeEventListener('kiln:studio', on);
			reject(new Error('timed out waiting for the Studio'));
		}, ms);
		window.addEventListener('kiln:studio', on);
	});
}

function editor(): EditorView | null {
	const el = document.querySelector<HTMLElement>('.cm-editor');
	return el ? EditorView.findFromDOM(el) : null;
}

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

function key(k: string, shift = false) {
	(document.activeElement as HTMLElement | null)?.blur();
	window.dispatchEvent(new KeyboardEvent('keydown', { key: k, metaKey: true, shiftKey: shift, bubbles: true }));
}

export async function runProjectsSelftest(exportDir: string, log: (ok: boolean, text: string) => void): Promise<boolean> {
	const expect = (cond: boolean, text: string) => {
		log(cond, text);
		if (!cond) throw new Error(text);
	};
	const cleanup: string[] = [];
	try {
		const info = await createProject({ kind: 'landing', designSystemId: 'mono', brief: 'A landing page for a small coffee roaster, with a subscription offer.' });
		const id = info.project.id;
		cleanup.push(id);
		expect(info.project.name.length > 0 && !info.missing, `created “${info.project.name}” in ${info.folder}`);
		const hist0 = await projectHistory(id);
		expect(hist0.revisions === 1 && !hist0.canUndo, 'one revision after create, nothing to undo');

		localStorage.setItem('kiln.studio.layout', JSON.stringify({ view: 'split', viewport: 1280, zoom: 'fit' }));
		const connected = nextEvent((e) => e.type === 'event' && String(e.line).startsWith('Bridge connected'), 15_000);
		await goto(`/studio/${id}`);
		await connected;
		log(true, 'studio open in split view, bridge connected');

		// Edit CSS in the code view.
		const tab = await until('styles.css tab', () => document.querySelector<HTMLButtonElement>('button.ftab[title="styles.css"]'));
		tab.click();
		const view = await until('styles.css in the editor', () => {
			const v = editor();
			return v && v.state.doc.toString().includes('{') && document.querySelector('button.ftab.on[title="styles.css"]') ? v : null;
		});
		const timings: number[] = [];
		const afterPause: number[] = [];
		for (let i = 0; i < 5; i++) {
			const refreshed = nextEvent((e) => e.type === 'refreshed' && e.path === 'styles.css');
			const t0 = performance.now();
			view.dispatch({ changes: { from: view.state.doc.length, insert: `\n.selftest-probe-${i} { outline: 2px solid red; }` } });
			const e = await refreshed;
			timings.push(performance.now() - t0);
			afterPause.push(Number(e.ms));
			expect(e.swapped === true, `edit ${i + 1}: stylesheet hot-swapped (no page reload)`);
			await sleep(300);
		}
		const med = median(afterPause);
		log(true, `CSS edit → preview: median ${Math.round(med)} ms after the typing pause, ${Math.round(median(timings))} ms from keystroke (150 ms pause included); all: ${afterPause.map((m) => Math.round(m)).join(', ')}`);
		expect(med < 300, 'save + preview refresh under 300 ms');
		const disk = await readFile(id, 'styles.css');
		expect(disk.text.includes('.selftest-probe-4'), 'styles.css on disk has the edits');

		// Code saves become one revision after a pause.
		const hist1 = await until('code revision', async () => {
			const h = await projectHistory(id);
			return h.revisions === 2 ? h : null;
		});
		expect(hist1.canUndo && (hist1.undoLabel ?? '').includes('styles.css'), `revision recorded: “${hist1.undoLabel}”`);

		// Undo / redo with the keyboard.
		const undone = nextEvent((e) => e.type === 'history' && e.verb === 'Undid');
		key('z');
		await undone;
		const afterUndo = await readFile(id, 'styles.css');
		expect(!afterUndo.text.includes('selftest-probe'), 'undo restored styles.css on disk');
		expect(!editor()!.state.doc.toString().includes('selftest-probe'), 'code view followed the undo');
		const hist2 = await projectHistory(id);
		expect(hist2.canRedo && !hist2.canUndo, 'redo available after undo');

		const redone = nextEvent((e) => e.type === 'history' && e.verb === 'Redid');
		key('z', true);
		await redone;
		expect((await readFile(id, 'styles.css')).text.includes('.selftest-probe-4'), 'redo brought the edits back');
		expect(editor()!.state.doc.toString().includes('.selftest-probe-4'), 'code view followed the redo');

		// HTML edit reloads the page.
		document.querySelector<HTMLButtonElement>('button.ftab[title="index.html"]')?.click();
		const htmlView = await until('index.html in the editor', () => {
			const v = editor();
			return v && v.state.doc.toString().includes('<html') ? v : null;
		});
		const reconnected = nextEvent((e) => e.type === 'event' && String(e.line).startsWith('Bridge connected'), 8000);
		const src = htmlView.state.doc.toString();
		const at = src.indexOf('</h1>');
		expect(at > 0, 'index.html has an h1');
		htmlView.dispatch({ changes: { from: at, insert: ' (selftest)' } });
		await reconnected;
		log(true, 'HTML edit reloaded the preview');

		// Exports.
		const h = await exportHtml(id, `${exportDir}/selftest.html`);
		expect(h.files >= 2 && h.bytes > 1000 && h.warnings.length === 0, `HTML export: ${h.files} files inlined, ${h.bytes} bytes, ${h.warnings.length} warnings → ${h.path}`);
		const z = await exportZip(id, `${exportDir}/selftest.zip`);
		expect(z.files >= 3, `ZIP export: ${z.files} files, ${z.bytes} bytes → ${z.path}`);

		// Rename, duplicate, trash.
		const renamed = await renameProject(id, 'Selftest Roaster');
		expect(renamed.project.name === 'Selftest Roaster' && renamed.folder.endsWith('selftest-roaster'), `renamed, folder now ${renamed.folder}`);
		const dup = await duplicateProject(id);
		cleanup.push(dup.project.id);
		expect(dup.project.name === 'Selftest Roaster copy', `duplicated as “${dup.project.name}”`);
		await trashProject(dup.project.id);
		const list = await listProjects();
		expect(!list.some((p) => p.project.id === dup.project.id) && list.some((p) => p.project.id === id), 'duplicate moved to Trash, original still listed');
		log(true, `left open for manual checks: ${renamed.folder}`);
		return true;
	} catch (e) {
		log(false, `stopped: ${(e as Error).message}`);
		return false;
	} finally {
		void commands.devLog(`SELFTEST projects done (${cleanup.length} projects created)`);
	}
}
