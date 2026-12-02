<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		ChevronDown,
		CodeXml,
		Columns2,
		Download,
		Eye,
		FolderOpen,
		Hand,
		History,
		House,
		LoaderCircle,
		MessageSquarePlus,
		Monitor,
		MousePointer2,
		Pencil,
		Redo2,
		RotateCw,
		Smartphone,
		Sparkles,
		Tablet,
		TriangleAlert,
		Type,
		Undo2
	} from '@lucide/svelte';
	import { onDestroy, onMount, type Component } from 'svelte';
	import type { PreviewMode } from '#lib/bridge/protocol.ts';
	import { previewApi } from '#lib/ipc/preview.ts';
	import {
		closeProject,
		onHistoryChanged,
		onProjectChanged,
		openProject,
		projectFiles,
		redo as redoProject,
		revealProject,
		undo as undoProject,
		type HistoryChange,
		type OpenedProject,
		type ProjectInfo
	} from '#lib/ipc/projects.ts';
	import ExportModal from '#lib/projects/ExportModal.svelte';
	import { kindMeta } from '#lib/projects/meta.ts';
	import RenameModal from '#lib/projects/RenameModal.svelte';
	import { projects } from '#lib/projects/store.svelte.ts';
	import Canvas from '#lib/studio/canvas/Canvas.svelte';
	import CodeView from '#lib/studio/code/CodeView.svelte';
	import {
		DEFAULT_LAYOUT,
		onlyStyles,
		parseLayout,
		parseWidth,
		stepZoom,
		VIEWPORTS,
		viewportLabel,
		ZOOMS,
		zoomLabel,
		type StudioLayout
	} from '#lib/studio/viewport.ts';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	const LAYOUT_KEY = 'kiln.studio.layout';
	const VP_ICONS: Record<number, Component> = { 1280: Monitor, 768: Tablet, 390: Smartphone };

	const api = previewApi();
	const id = $derived(page.params.id ?? '');

	let opened = $state<OpenedProject | null>(null);
	let loadError = $state<string | null>(null);
	let origin = $state('');
	let layout = $state<StudioLayout>({ ...DEFAULT_LAYOUT });
	let mode = $state<PreviewMode>('select');
	let scale = $state(1);
	let shownFile = $state('index.html');
	let codePath = $state('index.html');
	let canvasWidth = $state(0);
	let canvas: Canvas | undefined = $state();
	let codeView: CodeView | undefined = $state();
	let busy = $state(false);
	let renaming = $state<ProjectInfo | null>(null);
	let exporting = $state<ProjectInfo | null>(null);
	let zoomAnchor = $state<DOMRect | null>(null);
	let customWidth = $state('');
	let unlisten: (() => void)[] = [];
	let openedId: string | null = null;

	/** Debug builds: lets the projects self-test (/dev/selftest) follow what the Studio does. */
	function devEmit(detail: Record<string, unknown>) {
		if (import.meta.env.DEV) window.dispatchEvent(new CustomEvent('kiln:studio', { detail }));
	}

	const info = $derived(opened?.info);
	const history = $derived(opened?.history);
	const ds = $derived(opened?.designSystem ?? null);
	const showCanvas = $derived(layout.view !== 'code');
	const showCode = $derived(layout.view !== 'preview');

	function saveLayout() {
		try {
			localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
		} catch {
			/* storage unavailable */
		}
	}

	function setLayout(patch: Partial<StudioLayout>) {
		layout = { ...layout, ...patch };
		saveLayout();
	}

	onMount(() => {
		try {
			layout = parseLayout(localStorage.getItem(LAYOUT_KEY));
		} catch {
			/* storage unavailable */
		}
	});

	// (Re)open when the route's id changes.
	$effect(() => {
		const pid = id;
		if (pid && pid !== openedId) void load(pid);
	});

	async function load(pid: string) {
		if (openedId) void closeProject(openedId).catch(() => {});
		openedId = pid;
		opened = null;
		loadError = null;
		try {
			const [o, org] = await Promise.all([openProject(pid), origin ? Promise.resolve(origin) : api.origin()]);
			if (openedId !== pid) return;
			origin = org;
			opened = o;
			shownFile = o.info.project.entry;
			const first = o.files.find((f) => f.path === o.info.project.entry) ?? o.files.find((f) => f.kind === 'html');
			codePath = first?.path ?? 'index.html';
			projects.upsert(o.info);
		} catch (e) {
			loadError = (e as Error).message;
		}
	}

	onMount(() => {
		void (async () => {
			unlisten.push(
				await onProjectChanged((pid, paths) => {
					if (pid === openedId) void diskChanged(paths, false);
				}),
				await onHistoryChanged((pid, h) => {
					if (pid === openedId && opened) opened.history = h;
				})
			);
		})();
	});

	onDestroy(() => {
		for (const u of unlisten) u();
		void codeView?.settle();
		if (openedId) void closeProject(openedId).catch(() => {});
	});

	async function refreshFiles(paths: string[]) {
		if (!opened) return;
		const known = new Set(opened.files.map((f) => f.path));
		if (paths.length && paths.every((p) => known.has(p))) return;
		try {
			opened.files = await projectFiles(opened.info.project.id);
		} catch {
			/* keep the old list */
		}
	}

	/** Files changed on disk: update the code view, then the preview. */
	async function diskChanged(paths: string[], force: boolean) {
		const started = performance.now();
		void refreshFiles(paths);
		await codeView?.diskChanged(paths, force);
		let swapped = false;
		if (canvas && showCanvas) {
			if (onlyStyles(paths)) swapped = (await canvas.reloadStyles(paths)).swapped;
			else canvas.reloadNow();
		}
		const ms = Math.round(performance.now() - started);
		api.log(`disk change (${force ? 'undo/redo' : 'outside Kiln'}): ${paths.join(', ') || 'rescan'} · preview ${swapped ? 'hot-swapped' : 'reloaded'} in ${ms} ms`);
		devEmit({ type: 'disk', paths, force, swapped, ms });
	}

	/** A code-view save landed: refresh the preview as cheaply as possible. */
	async function onSaved(path: string, kind: string, startedAt: number) {
		if (!canvas || !showCanvas) return;
		if (kind === 'css') {
			const r = await canvas.reloadStyles([path]);
			const total = performance.now() - startedAt;
			api.log(
				`code view: ${path} saved and ${r.swapped ? `hot-swapped (bridge ${Math.round(r.ms)} ms)` : 'reloaded'} in ${Math.round(total)} ms after the 150 ms typing pause`
			);
			devEmit({ type: 'refreshed', path, swapped: r.swapped, ms: total });
		} else {
			canvas.reloadNow();
			devEmit({ type: 'refreshed', path, swapped: false, ms: performance.now() - startedAt });
		}
	}

	async function applyHistory(fn: (id: string) => Promise<HistoryChange>, verb: string) {
		if (!opened || busy) return;
		busy = true;
		try {
			await codeView?.settle();
			const before = verb === 'Undid' ? opened.history.undoLabel : opened.history.redoLabel;
			const r = await fn(opened.info.project.id);
			opened.history = r.history;
			if (r.changed.length) await diskChanged(r.changed, true);
			devEmit({ type: 'history', verb, changed: r.changed });
			toasts.show(`${verb}: ${before ?? 'last change'}`);
		} catch (e) {
			toasts.show(`${verb === 'Undid' ? 'Undo' : 'Redo'} failed: ${(e as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}

	const undo = () => applyHistory(undoProject, 'Undid');
	const redo = () => applyHistory(redoProject, 'Redid');

	function inTextField(t: EventTarget | null) {
		const el = t as HTMLElement | null;
		return !!el?.closest?.('input, textarea, select, [contenteditable], .cm-editor');
	}

	function onKey(e: KeyboardEvent) {
		const mod = e.metaKey || e.ctrlKey;
		if (mod && e.key.toLowerCase() === 'z' && !inTextField(e.target)) {
			e.preventDefault();
			if (e.shiftKey) void redo();
			else void undo();
			return;
		}
		if (inTextField(e.target) || mod || e.altKey) {
			if (mod && (e.key === '=' || e.key === '+')) {
				e.preventDefault();
				setLayout({ zoom: stepZoom(scale, 1) });
			} else if (mod && e.key === '-') {
				e.preventDefault();
				setLayout({ zoom: stepZoom(scale, -1) });
			} else if (mod && e.key === '0') {
				e.preventDefault();
				setLayout({ zoom: 'fit' });
			}
			return;
		}
		if (e.key === 'v' || e.key === 'V') mode = 'select';
		else if (e.key === 'h' || e.key === 'H') mode = 'interact';
	}

	function applyCustomWidth(e: Event) {
		e.preventDefault();
		const w = parseWidth(customWidth);
		if (w === null) {
			toasts.show('Enter a width between 240 and 3840 px', 'error');
			return;
		}
		setLayout({ viewport: w });
		zoomAnchor = null;
	}

	function openExport() {
		if (!info) return;
		const target = info;
		void (codeView?.settle() ?? Promise.resolve()).then(() => (exporting = target));
	}

	function renamed(i: ProjectInfo) {
		if (opened) opened.info = i;
		projects.upsert(i);
	}
</script>

<svelte:window onkeydown={onKey} />
<svelte:head><title>{info ? `${info.project.name} · Kiln` : 'Kiln'}</title></svelte:head>

<div class="studio">
	<header class="topbar titlebar has-traffic" data-tauri-drag-region>
		<a class="btn ghost icon sm" href="/" data-tip="Home" aria-label="Home"><House /></a>
		{#if info}
			<button class="proj-name" onclick={() => (renaming = info)} data-tip="Rename">
				<span class="truncate">{info.project.name}</span><span class="icon-sm subtle"><Pencil /></span>
			</button>
			{#if ds}
				<span class="chip sm ds-chip" title="Design system"><span class="swatch" style:background={ds.swatches.accent}></span>{ds.name}</span>
			{/if}
		{/if}
		<div class="center-tools">
			<div class="seg sm" role="radiogroup" aria-label="View">
				<button class:on={layout.view === 'preview'} role="radio" aria-checked={layout.view === 'preview'} onclick={() => setLayout({ view: 'preview' })}>
					<span class="icon-sm"><Eye /></span>Preview
				</button>
				<button class:on={layout.view === 'split'} role="radio" aria-checked={layout.view === 'split'} onclick={() => setLayout({ view: 'split' })}>
					<span class="icon-sm"><Columns2 /></span>Split
				</button>
				<button class:on={layout.view === 'code'} role="radio" aria-checked={layout.view === 'code'} onclick={() => setLayout({ view: 'code' })}>
					<span class="icon-sm"><CodeXml /></span>Code
				</button>
			</div>
			{#if showCanvas}
				<div class="seg sm" role="radiogroup" aria-label="Viewport">
					{#each VIEWPORTS as v (v.width)}
						{@const Icon = VP_ICONS[v.width]}
						<button
							class:on={layout.viewport === v.width}
							role="radio"
							aria-checked={layout.viewport === v.width}
							aria-label="{v.label} · {v.width}"
							data-tip="{v.label} · {v.width}"
							onclick={() => setLayout({ viewport: v.width })}
						>
							<span class="icon-sm"><Icon /></span>
						</button>
					{/each}
				</div>
			{/if}
		</div>
		<span class="spacer"></span>
		<button class="btn ghost icon sm" data-tip={history?.canUndo ? `Undo ${history.undoLabel ?? ''}  ⌘Z` : 'Nothing to undo'} aria-label="Undo" disabled={!history?.canUndo || busy} onclick={undo}><Undo2 /></button>
		<button class="btn ghost icon sm" data-tip={history?.canRedo ? `Redo ${history.redoLabel ?? ''}  ⇧⌘Z` : 'Nothing to redo'} aria-label="Redo" disabled={!history?.canRedo || busy} onclick={redo}><Redo2 /></button>
		<button class="btn ghost sm" disabled data-tip="Revision history view comes later · {history?.revisions ?? 0} revisions"><span class="icon-sm"><History /></span>History</button>
		<button class="btn sm" onclick={openExport} disabled={!info}><span class="icon-sm"><Download /></span>Export</button>
	</header>

	{#if loadError}
		<div class="center">
			<EmptyState icon={TriangleAlert} title="Couldn't open this project">
				{loadError}
				{#snippet actions()}
					<button class="btn" onclick={() => goto('/projects')}>Back to projects</button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !opened || !origin}
		<div class="center subtle"><span class="spin"><LoaderCircle /></span>Opening…</div>
	{:else}
		{@const p = opened.info.project}
		<div class="body" class:split={layout.view === 'split'} class:code-only={layout.view === 'code'}>
			<section class="chat">
				<div class="chat-head"><strong>Chat</strong><span class="spacer"></span></div>
				<div class="msgs">
					{#if p.brief}
						<div class="msg-user">{p.brief}</div>
					{/if}
					<div class="msg-ai">
						<div class="who"><span class="role-chip">Kiln</span><span class="spacer"></span></div>
						<p class="small">
							Started from the <b>{kindMeta(p.kind).label.toLowerCase()}</b> template{ds ? ` in ${ds.name}` : ''}. Chat with the
							design agent is coming next — for now, edit the code or double-click text in the preview.
						</p>
					</div>
				</div>
				<div class="chat-foot">
					<button class="btn ghost sm" onclick={() => revealProject(p.id).catch((e) => toasts.show(e.message, 'error'))}>
						<span class="icon-sm"><FolderOpen /></span><span class="mono xs truncate">{opened.info.folder}</span>
					</button>
					<div class="composer disabled">
						<textarea rows="2" disabled placeholder="Describe a change… (agent coming soon)"></textarea>
						<div class="bar"><span class="spacer"></span><span class="send"><Sparkles /></span></div>
					</div>
				</div>
			</section>

			{#if showCanvas}
				<section class="canvas-col">
					<div class="frame-bar">
						<button class="btn ghost icon sm" data-tip="Reload" aria-label="Reload preview" onclick={() => canvas?.reloadNow()}><RotateCw /></button>
						<div class="url">
							<span class="icon-sm"><CodeXml /></span>{shownFile}<span class="spacer"></span>
							<span class="mono xs subtle">{viewportLabel(layout.viewport, canvasWidth)}</span>
						</div>
						<span class="badge success"><span class="dot success"></span>Live</span>
					</div>
					<div class="canvas-host" bind:clientWidth={canvasWidth}>
						<Canvas
							bind:this={canvas}
							{api}
							{origin}
							projectId={p.id}
							entry={p.entry}
							{mode}
							width={layout.viewport}
							zoom={layout.zoom}
							onScale={(s) => (scale = s)}
							onFile={(f) => (shownFile = f)}
							onEdited={(f) => codeView?.diskChanged([f], false)}
							onEvent={(line, level) => {
								if (level === 'error') toasts.show(line, 'error');
								api.log(line);
								devEmit({ type: 'event', line, level: level ?? 'info' });
							}}
						/>
					</div>
					<div class="tool-dock">
						<button class:on={mode === 'select'} data-tip="Select  V" aria-label="Select" onclick={() => (mode = 'select')}><MousePointer2 /></button>
						<button class:on={mode === 'interact'} data-tip="Interact  H" aria-label="Interact" onclick={() => (mode = 'interact')}><Hand /></button>
						<button disabled data-tip="Comments come later" aria-label="Comment"><MessageSquarePlus /></button>
						<button disabled data-tip="Double-click text in Select mode to edit it" aria-label="Edit text"><Type /></button>
						<div class="vdivider"></div>
						<button
							class="zoom"
							aria-haspopup="menu"
							aria-expanded={!!zoomAnchor}
							onclick={(e) => (zoomAnchor = zoomAnchor ? null : e.currentTarget.getBoundingClientRect())}
						>
							{zoomLabel(layout.zoom, scale)}<span class="icon-sm"><ChevronDown /></span>
						</button>
					</div>
				</section>
			{/if}

			{#if showCode}
				<section class="code-col">
					<CodeView
						bind:this={codeView}
						projectId={p.id}
						files={opened.files}
						path={codePath}
						onPath={(path) => (codePath = path)}
						{onSaved}
						onError={(m) => toasts.show(m, 'error')}
					/>
				</section>
			{/if}
		</div>
	{/if}
</div>

<PopMenu anchor={zoomAnchor} width={220} onclose={() => (zoomAnchor = null)}>
	<div class="menu-label">Zoom</div>
	<button role="menuitemradio" aria-checked={layout.zoom === 'fit'} onclick={() => setLayout({ zoom: 'fit' })}>
		Fit to window<span class="spacer"></span><span class="kbd">⌘0</span>
	</button>
	{#each ZOOMS as z (z)}
		<button role="menuitemradio" aria-checked={layout.zoom === z} onclick={() => setLayout({ zoom: z })}>
			{Math.round(z * 100)}%{#if z === 1}<span class="spacer"></span><span class="xs subtle">actual size</span>{/if}
		</button>
	{/each}
	<div class="sep"></div>
	<div class="menu-label">Page width</div>
	<button role="menuitemradio" aria-checked={layout.viewport === 'fill'} onclick={() => setLayout({ viewport: 'fill' })}>Fill the canvas</button>
	<form class="cw" onsubmit={applyCustomWidth}>
		<input class="input sm" bind:value={customWidth} placeholder="Custom, e.g. 1440" aria-label="Custom width in px" inputmode="numeric" />
		<button class="btn sm" type="submit">Set</button>
	</form>
</PopMenu>

<RenameModal target={renaming} onclose={() => (renaming = null)} ondone={renamed} />
<ExportModal target={exporting} onclose={() => (exporting = null)} />

<style>
	.studio {
		height: 100vh;
		display: grid;
		grid-template-rows: 46px 1fr;
		background: var(--canvas);
	}
	.topbar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding-right: 10px;
		background: var(--surface);
		border-bottom: 1px solid var(--border);
		position: relative;
		height: 46px;
	}
	.proj-name {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-weight: 600;
		padding: 4px 8px;
		border-radius: 6px;
		border: 0;
		background: none;
		cursor: pointer;
		color: var(--text);
		max-width: 260px;
	}
	.proj-name:hover {
		background: var(--surface-2);
	}
	.ds-chip .swatch {
		width: 12px;
		height: 12px;
		border-radius: 3px;
	}
	.center-tools {
		position: absolute;
		left: 50%;
		transform: translateX(-50%);
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.center {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-height: 0;
	}
	.spin {
		display: grid;
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	.body {
		display: grid;
		grid-template-columns: 340px minmax(0, 1fr);
		min-height: 0;
	}
	.body.split {
		grid-template-columns: 340px minmax(0, 1fr) minmax(0, 1fr);
	}
	.chat {
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--surface);
		border-right: 1px solid var(--border);
	}
	.chat-head {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 10px 8px 14px;
		border-bottom: 1px solid var(--border);
		height: 41px;
	}
	.msgs {
		flex: 1;
		overflow: auto;
		padding: 14px;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.msg-user {
		align-self: flex-end;
		max-width: 90%;
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-radius: 14px 14px 4px 14px;
		padding: 9px 12px;
		white-space: pre-wrap;
	}
	.msg-ai {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--text-3);
	}
	.role-chip {
		font-size: 11px;
		font-weight: 600;
		padding: 1px 7px;
		border-radius: 99px;
		background: var(--accent-soft);
		color: var(--accent);
	}
	.chat-foot {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 0 10px 10px;
	}
	.chat-foot > .btn {
		justify-content: flex-start;
		max-width: 100%;
		color: var(--text-3);
	}
	.composer {
		border: 1px solid var(--border-strong);
		border-radius: 14px;
		background: var(--surface);
	}
	.composer.disabled {
		opacity: 0.6;
	}
	.composer textarea {
		width: 100%;
		border: 0;
		outline: none;
		resize: none;
		padding: 9px 12px 4px;
		background: transparent;
		min-height: 44px;
	}
	.composer .bar {
		display: flex;
		align-items: center;
		padding: 6px 8px;
	}
	.send {
		width: 28px;
		height: 28px;
		border-radius: 8px;
		background: var(--surface-2);
		color: var(--text-3);
		display: grid;
		place-items: center;
	}
	.send :global(svg) {
		width: 14px;
		height: 14px;
	}
	.canvas-col {
		position: relative;
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--canvas);
	}
	.frame-bar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 10px 16px 0;
		color: var(--text-3);
		font-size: 12px;
	}
	.url {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 6px;
		height: 26px;
		padding: 0 10px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 7px;
		color: var(--text-2);
		min-width: 0;
		font-family: var(--font-mono);
	}
	.canvas-host {
		flex: 1;
		min-height: 0;
		display: flex;
		padding-bottom: 56px;
	}
	.tool-dock {
		position: absolute;
		bottom: 12px;
		left: 50%;
		transform: translateX(-50%);
		display: flex;
		align-items: center;
		gap: 2px;
		padding: 4px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 12px;
		box-shadow: var(--shadow-lg);
		z-index: 10;
	}
	.tool-dock button {
		width: 32px;
		height: 32px;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-2);
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.tool-dock button:hover:not(:disabled) {
		background: var(--surface-2);
		color: var(--text);
	}
	.tool-dock button:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.tool-dock button.on {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.tool-dock :global(svg) {
		width: 16px;
		height: 16px;
	}
	.tool-dock .zoom {
		display: inline-flex;
		width: auto;
		gap: 4px;
		padding: 0 8px;
		font-size: 12px;
		white-space: nowrap;
	}
	.tool-dock .zoom :global(svg) {
		width: 12px;
		height: 12px;
	}
	.vdivider {
		width: 1px;
		align-self: stretch;
		margin: 6px 4px;
		background: var(--border);
	}
	.code-col {
		min-width: 0;
		min-height: 0;
		border-left: 1px solid var(--border);
	}
	.cw {
		display: flex;
		gap: 6px;
		padding: 4px 8px 6px;
	}
	.cw .input {
		flex: 1;
		min-width: 0;
	}
</style>
