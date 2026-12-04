<!--
	Code view: CodeMirror over the project's text files. Edits autosave 150 ms
	after typing stops, guarded by the hash of the version they were made
	against; a mismatch (someone else changed the file) shows a conflict banner.
	Motion files (motion.json and the motion.css / motion.js generated from it)
	open read-only until "Edit anyway".
-->
<script lang="ts">
	import { indentWithTab } from '@codemirror/commands';
	import { Annotation, Compartment, EditorState, RangeSetBuilder, StateEffect, StateField, type Transaction } from '@codemirror/state';
	import { Decoration, EditorView, keymap, type DecorationSet } from '@codemirror/view';
	import { Clapperboard, FileCode, FileJson, FileText, Palette, RefreshCw, TriangleAlert } from '@lucide/svelte';
	import { basicSetup } from 'codemirror';
	import { onDestroy } from 'svelte';
	import type { Component } from 'svelte';
	import { IpcError, readFile, writeFile, type FileKind, type ProjectFile } from '#lib/ipc/projects.ts';
	import { EDITABLE, kilnHighlight, kilnTheme, languageFor } from './editor.ts';

	interface Props {
		projectId: string;
		files: ProjectFile[];
		/** Open file (project-relative). */
		path: string;
		onPath: (path: string) => void;
		/** A save reached the disk. `startedAt` is performance.now() when it began. */
		onSaved?: (path: string, kind: FileKind, startedAt: number) => void;
		onError?: (message: string) => void;
		/** Lines of the element selected in the preview, shown highlighted. */
		highlight?: { path: string; from: number; to: number } | null;
		/** A click on a line of the open file (selects its element in the preview). */
		onLineClick?: (path: string, line: number) => void;
	}

	let { projectId, files, path, onPath, onSaved, onError, highlight = null, onLineClick }: Props = $props();

	/** Highlighted line range (1-based, inclusive), or null. */
	const setLines = StateEffect.define<{ from: number; to: number } | null>();
	const selLine = Decoration.line({ class: 'cm-kiln-sel' });
	const linesField = StateField.define<DecorationSet>({
		create: () => Decoration.none,
		update(deco, tr) {
			let next = deco.map(tr.changes);
			for (const e of tr.effects) {
				if (!e.is(setLines)) continue;
				if (!e.value) {
					next = Decoration.none;
					continue;
				}
				const b = new RangeSetBuilder<Decoration>();
				const doc = tr.state.doc;
				const from = Math.max(1, Math.min(e.value.from, doc.lines));
				const to = Math.max(from, Math.min(e.value.to, doc.lines, from + 2000));
				for (let n = from; n <= to; n++) b.add(doc.line(n).from, doc.line(n).from, selLine);
				next = b.finish();
			}
			return next;
		},
		provide: (f) => EditorView.decorations.from(f)
	});
	// The click handler lives in each buffer's extensions; it calls the current prop.
	let lineClick: typeof onLineClick;
	$effect(() => {
		lineClick = onLineClick;
	});

	const SAVE_DELAY = 150;
	/** The animation spec and the code Kiln generates from it. */
	const MOTION = ['motion.json', 'motion.css', 'motion.js'];
	/** Motion files the user chose to edit by hand (this session). */
	let unlocked = $state<string[]>([]);
	/** What the last save of motion.json did (regenerated, or its errors). */
	let motionNote = $state<string | null>(null);
	const lockMode = new Compartment();
	const lockedFor = (p: string) => EditorState.readOnly.of(MOTION.includes(p) && !unlocked.includes(p));
	/** Marks changes that came from disk, so they aren't saved back. */
	const fromDisk = Annotation.define<boolean>();

	interface Doc {
		state: EditorState;
		/** Hash of the disk version the buffer is based on. */
		hash: string;
		dirty: boolean;
		conflict: boolean;
		kind: FileKind;
	}

	// Plain Map on purpose: buffers are not rendered state.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const docs = new Map<string, Doc>();
	let host: HTMLDivElement | undefined = $state();
	let view: EditorView | null = null;
	let shown = $state<string | null>(null);
	let loading = $state(false);
	let conflictFor = $state<string | null>(null);
	let saving = $state(false);
	let timer: ReturnType<typeof setTimeout> | null = null;
	let chain: Promise<void> = Promise.resolve();
	const language = new Compartment();

	const editable = $derived(files.filter((f) => EDITABLE.has(f.kind)));
	const kindOf = (p: string): FileKind => files.find((f) => f.path === p)?.kind ?? 'text';

	const ICONS: Partial<Record<FileKind, Component>> = { html: FileCode, css: Palette, js: FileCode, json: FileJson };

	function extensions(kind: FileKind, p: string) {
		return [
			basicSetup,
			lockMode.of(lockedFor(p)),
			keymap.of([
				indentWithTab,
				{
					key: 'Mod-s',
					preventDefault: true,
					run: () => {
						flush();
						return true;
					}
				}
			]),
			language.of(languageFor(kind)),
			linesField,
			EditorView.domEventHandlers({
				click: (e, v) => {
					const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
					if (pos === null || !shown || !v.state.selection.main.empty) return false;
					lineClick?.(shown, v.state.doc.lineAt(pos).number);
					return false;
				}
			}),
			kilnTheme,
			kilnHighlight,
			EditorView.updateListener.of((u) => {
				if (!u.docChanged || !shown) return;
				const remote = u.transactions.some((tr: Transaction) => tr.annotation(fromDisk));
				const d = docs.get(shown);
				if (!d || remote) return;
				d.dirty = true;
				schedule();
			})
		];
	}

	function schedule() {
		if (timer) clearTimeout(timer);
		timer = setTimeout(flush, SAVE_DELAY);
	}

	/** Queue a save of every dirty buffer (saves run one at a time). */
	function flush() {
		if (timer) clearTimeout(timer);
		timer = null;
		for (const [p, d] of docs) if (d.dirty && !d.conflict) chain = chain.then(() => save(p));
	}

	async function save(p: string, force = false) {
		const d = docs.get(p);
		if (!d || (!d.dirty && !force) || (d.conflict && !force)) return;
		const text = (p === shown && view ? view.state : d.state).doc.toString();
		const startedAt = performance.now();
		d.dirty = false;
		saving = true;
		try {
			const out = await writeFile(projectId, p, text, force ? null : d.hash);
			d.hash = out.hash;
			d.conflict = false;
			if (conflictFor === p) conflictFor = null;
			if (p === 'motion.json') motionNote = out.notice ?? null;
			// Saving motion.json regenerates motion.css and motion.js.
			if (out.also?.length) void diskChanged(out.also);
			onSaved?.(p, d.kind, startedAt);
		} catch (e) {
			d.dirty = true;
			if (e instanceof IpcError && e.kind === 'conflict') {
				d.conflict = true;
				if (p === shown) conflictFor = p;
			} else {
				onError?.(`Couldn't save ${p}: ${(e as Error).message}`);
			}
		} finally {
			saving = false;
		}
	}

	async function load(p: string) {
		if (!host) return;
		// Park the current buffer.
		if (shown && view) {
			const cur = docs.get(shown);
			if (cur) cur.state = view.state;
		}
		let d = docs.get(p);
		if (!d) {
			loading = true;
			try {
				const ft = await readFile(projectId, p);
				const kind = kindOf(p);
				d = { state: EditorState.create({ doc: ft.text, extensions: extensions(kind, p) }), hash: ft.hash, dirty: false, conflict: false, kind };
				docs.set(p, d);
			} catch (e) {
				onError?.(`Couldn't open ${p}: ${(e as Error).message}`);
				return;
			} finally {
				loading = false;
			}
		}
		if (path !== p) return; // another file was picked meanwhile
		shown = p;
		conflictFor = d.conflict ? p : null;
		if (!view) view = new EditorView({ state: d.state, parent: host });
		else view.setState(d.state);
		shownLines = '';
	}

	$effect(() => {
		const p = path;
		if (host && p && p !== shown) void load(p);
	});

	// Show the selected element's lines in the open file, scrolled into view.
	let shownLines = '';
	$effect(() => {
		const h = highlight && highlight.path === shown ? { from: highlight.from, to: highlight.to } : null;
		const key = h ? `${shown}:${h.from}-${h.to}` : '';
		if (!view || key === shownLines) return;
		shownLines = key;
		const effects: StateEffect<unknown>[] = [setLines.of(h)];
		if (h) {
			const doc = view.state.doc;
			const line = doc.line(Math.max(1, Math.min(h.from, doc.lines)));
			effects.push(EditorView.scrollIntoView(line.from, { y: 'nearest', yMargin: 48 }));
		}
		view.dispatch({ effects });
	});

	// Keep `path` valid when files come and go (undo can remove a file).
	$effect(() => {
		if (editable.length && !editable.some((f) => f.path === path)) onPath(editable[0].path);
	});

	/** Replace a buffer with disk text, touching only the span that differs. */
	function applyDisk(p: string, text: string, hash: string) {
		const d = docs.get(p);
		if (!d) return;
		const st = p === shown && view ? view.state : d.state;
		const old = st.doc.toString();
		d.hash = hash;
		d.dirty = false;
		d.conflict = false;
		if (old === text) return;
		let a = 0;
		while (a < old.length && a < text.length && old[a] === text[a]) a++;
		let b = 0;
		while (b < old.length - a && b < text.length - a && old[old.length - 1 - b] === text[text.length - 1 - b]) b++;
		const spec = {
			changes: { from: a, to: old.length - b, insert: text.slice(a, text.length - b) },
			annotations: [fromDisk.of(true)]
		};
		if (p === shown && view) view.dispatch(spec);
		else d.state = d.state.update(spec).state;
	}

	/**
	 * Files changed on disk (outside edit, preview edit, undo/redo). Clean
	 * buffers follow the disk; edited ones get a conflict banner. `force` drops
	 * local edits (undo/redo wins).
	 */
	export async function diskChanged(paths: string[], force = false) {
		const all = paths.length === 0;
		for (const [p, d] of docs) {
			if (!all && !paths.includes(p)) continue;
			if (d.dirty && !force) {
				d.conflict = true;
				if (p === shown) conflictFor = p;
				continue;
			}
			try {
				const ft = await readFile(projectId, p);
				applyDisk(p, ft.text, ft.hash);
				if (conflictFor === p) conflictFor = null;
			} catch {
				docs.delete(p); // removed on disk
				if (p === shown) shown = null;
			}
		}
	}

	/** Let the user edit a motion file by hand. */
	function unlock(p: string) {
		unlocked = [...unlocked, p];
		const effects = lockMode.reconfigure(lockedFor(p));
		const d = docs.get(p);
		if (p === shown && view) view.dispatch({ effects });
		else if (d) d.state = d.state.update({ effects }).state;
	}

	/** Save pending edits now (before undo, export, leaving). */
	export async function settle(): Promise<void> {
		flush();
		await chain;
	}

	async function useDisk() {
		if (conflictFor) {
			const d = docs.get(conflictFor);
			if (d) d.dirty = false;
			await diskChanged([conflictFor], true);
		}
	}

	async function keepMine() {
		const p = conflictFor;
		if (!p) return;
		chain = chain.then(() => save(p, true));
		await chain;
	}

	onDestroy(() => {
		flush();
		view?.destroy();
	});
</script>

<div class="code">
	<div class="tabs-row" role="tablist" aria-label="Files">
		{#each editable as f (f.path)}
			{@const Icon = ICONS[f.kind] ?? FileText}
			<button class="ftab" class:on={f.path === path} role="tab" aria-selected={f.path === path} onclick={() => onPath(f.path)} title={f.path}>
				<span class="icon-sm"><Icon /></span>{f.path}
			</button>
		{/each}
		<span class="spacer"></span>
		<span class="xs subtle state" aria-live="polite">{loading ? 'Opening…' : saving ? 'Saving…' : 'Autosaves'}</span>
	</div>
	{#if conflictFor}
		<div class="conflict" role="alert">
			<span class="icon-sm"><TriangleAlert /></span>
			<span class="grow small"><b>{conflictFor}</b> changed on disk while you were editing it.</span>
			<button class="btn sm" onclick={useDisk} data-tip="Drop your unsaved edits and load the file as it is on disk"><RefreshCw />Load disk version</button>
			<button class="btn sm" onclick={keepMine} data-tip="Save your version over the file on disk">Overwrite with mine</button>
		</div>
	{/if}
	{#if shown && MOTION.includes(shown)}
		{@const spec = shown === 'motion.json'}
		<div class="motion-note" role="note" data-testid="motion-banner">
			<span class="icon-sm"><Clapperboard /></span>
			<span class="grow small">
				{#if spec}
					The animation spec. Saving it regenerates motion.css and motion.js; the Motion agent edits it too.
				{:else}
					Generated from motion.json. A block you edit by hand is kept as custom code, and the spec no longer changes that animation.
				{/if}
				{#if spec && motionNote}<b class="mnote">{motionNote}</b>{/if}
			</span>
			{#if !unlocked.includes(shown)}
				<button
					class="btn sm"
					onclick={() => unlock(shown!)}
					data-tip={spec ? 'Edit the spec by hand; invalid JSON is not applied' : 'Edit the generated code by hand; edited blocks become custom code'}>Edit anyway</button
				>
			{/if}
		</div>
	{/if}
	{#if !editable.length}
		<p class="small subtle none">No text files in this project.</p>
	{/if}
	<div class="cm" bind:this={host}></div>
</div>

<style>
	.code :global(.cm-kiln-sel) {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.code {
		display: flex;
		flex-direction: column;
		min-height: 0;
		min-width: 0;
		height: 100%;
		background: var(--code-bg);
	}
	.tabs-row {
		display: flex;
		align-items: center;
		gap: 2px;
		padding: 6px 8px 0;
		border-bottom: 1px solid var(--border);
		background: var(--surface);
		overflow-x: auto;
		flex: none;
	}
	.ftab {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 10px;
		border: 1px solid transparent;
		border-bottom: 0;
		border-radius: 7px 7px 0 0;
		background: none;
		color: var(--text-3);
		font: 500 12px var(--font-mono);
		cursor: pointer;
		white-space: nowrap;
		margin-bottom: -1px;
	}
	.ftab:hover {
		color: var(--text);
	}
	.ftab.on {
		background: var(--code-bg);
		border-color: var(--border);
		color: var(--text);
	}
	.state {
		padding: 0 6px;
		white-space: nowrap;
	}
	.conflict {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 12px;
		background: var(--warning-soft);
		color: var(--text);
		flex: none;
	}
	.conflict > .icon-sm {
		color: var(--warning);
	}
	.motion-note {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 7px 12px;
		background: var(--surface-2);
		border-bottom: 1px solid var(--border);
		color: var(--text-2);
		flex: none;
	}
	.motion-note > .icon-sm {
		color: var(--accent);
	}
	.mnote {
		display: block;
		color: var(--text);
		font-weight: 500;
	}
	.cm {
		flex: 1;
		min-height: 0;
		overflow: hidden;
	}
	.cm :global(.cm-editor) {
		height: 100%;
	}
	.none {
		padding: 16px;
	}
</style>
