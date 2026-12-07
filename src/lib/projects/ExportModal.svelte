<script lang="ts">
	import { CircleCheck, FileArchive, FileCode, FileImage, FileText, FolderOpen, TriangleAlert } from '@lucide/svelte';
	import type { Component } from 'svelte';
	import {
		exportEngines,
		exportHtml,
		exportPdf,
		exportPng,
		exportZip,
		pickSavePath,
		revealPath,
		type ExportEngines,
		type ExportOutcome,
		type PdfEngine,
		type PdfLayout,
		type ProjectInfo
	} from '#lib/ipc/projects.ts';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { DEFAULT_CONTEXT, pdfLayouts, pngChoices, pngSuffix, pngTarget, type ExportContext, type PngChoice } from './export.ts';
	import { bytes, exportName } from './meta.ts';

	interface Props {
		target: ProjectInfo | null;
		/** The Studio's viewport, selection and slides (defaults elsewhere). */
		context?: ExportContext | null;
		onclose: () => void;
	}

	let { target, context = null, onclose }: Props = $props();

	type Format = 'html' | 'zip' | 'pdf' | 'png';
	const FORMATS: { id: Format; title: string; desc: string; icon: Component }[] = [
		{ id: 'html', title: 'Single HTML file', desc: 'CSS, scripts, images and fonts inlined. Opens anywhere, no folder needed.', icon: FileCode },
		{ id: 'zip', title: 'ZIP of the folder', desc: 'The project folder as it is — hand it to a developer or host it.', icon: FileArchive },
		{ id: 'pdf', title: 'PDF', desc: 'The page, paper pages, or one page per slide for decks. Text stays selectable.', icon: FileText },
		{ id: 'png', title: 'PNG', desc: 'The whole page, the first screen, the selected element or a slide.', icon: FileImage }
	];
	const ENGINE_KEY = 'kiln.export.engine';

	const ctx = $derived(context ?? DEFAULT_CONTEXT);
	const deck = $derived(ctx.slides > 0 || target?.project.kind === 'deck');
	const layouts = $derived(pdfLayouts(deck));
	const pngs = $derived(pngChoices(ctx));

	let format = $state<Format>('html');
	let layout = $state<PdfLayout>('page');
	let engine = $state<PdfEngine>('builtin');
	let png = $state<PngChoice>('page');
	let scale = $state(2);
	let engines = $state<ExportEngines | null>(null);
	let busy = $state(false);
	let done = $state<ExportOutcome | null>(null);

	$effect(() => {
		if (!target) return;
		done = null;
		layout = deck ? 'slides' : 'page';
		png = ctx.selection ? 'element' : deck && ctx.slides ? 'slide' : 'page';
		const saved = localStorage.getItem(ENGINE_KEY);
		engine = saved === 'chromium' ? 'chromium' : 'builtin';
		exportEngines()
			.then((e) => {
				engines = e;
				if (engine === 'chromium' && !e.chromium) engine = 'builtin';
				if (!e.builtin && e.chromium) engine = 'chromium';
			})
			.catch(() => (engines = { builtin: true, chromium: null, chromiumPath: null }));
	});

	const builtinOff = $derived(engines !== null && !engines.builtin);
	const canRun = $derived(
		format === 'html' || format === 'zip' || (format === 'pdf' ? !(engine === 'builtin' && builtinOff) : !builtinOff && !pngs.find((c) => c.id === png)?.disabled)
	);

	function setEngine(e: PdfEngine) {
		engine = e;
		localStorage.setItem(ENGINE_KEY, e);
	}

	async function run() {
		if (!target || busy || !canRun) return;
		const ext = format === 'png' ? 'png' : format;
		const base = exportName(target, ext);
		const name = format === 'png' ? base.replace(/\.png$/, `${pngSuffix(png, ctx)}.png`) : base;
		const kinds: Record<Format, string> = { html: 'HTML', zip: 'ZIP archive', pdf: 'PDF', png: 'PNG image' };
		const path = await pickSavePath(name, kinds[format], [ext]);
		if (!path) return;
		busy = true;
		try {
			const id = target.project.id;
			if (format === 'html') done = await exportHtml(id, path);
			else if (format === 'zip') done = await exportZip(id, path);
			else if (format === 'pdf') done = await exportPdf(id, path, { layout, engine, width: ctx.width });
			else done = await exportPng(id, path, { target: pngTarget(png, ctx), width: ctx.width, height: ctx.height, scale });
		} catch (e) {
			toasts.show(`Export failed: ${(e as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}

	function reveal() {
		if (done) void revealPath(done.path).catch((e) => toasts.show((e as Error).message, 'error'));
	}

	const summary = $derived.by(() => {
		if (!done) return '';
		if (done.pages != null) return `Exported ${done.pages} ${done.pages === 1 ? 'page' : 'pages'} · ${bytes(done.bytes)}`;
		if (format === 'png') return `Exported a PNG · ${bytes(done.bytes)}`;
		return `Exported ${done.files} ${done.files === 1 ? 'file' : 'files'} · ${bytes(done.bytes)}`;
	});
</script>

<Modal open={!!target} title="Export" subtitle={target?.project.name} width={540} {busy} {onclose}>
	{#if done}
		<div class="result">
			<span class="ok"><CircleCheck /></span>
			<div class="grow" style="min-width:0">
				<div style="font-weight:600" data-testid="export-done">{summary}</div>
				<div class="mono xs subtle truncate" title={done.path}>{done.path}</div>
			</div>
		</div>
		{#if done.warnings.length}
			<div class="callout warning warn">
				<span class="icon-sm"><TriangleAlert /></span>
				<ul>
					{#each done.warnings as w, i (i)}<li class="small">{w}</li>{/each}
				</ul>
			</div>
		{/if}
	{:else}
		<div class="formats" role="radiogroup" aria-label="Format">
			{#each FORMATS as f (f.id)}
				<button class="fmt" class:on={format === f.id} role="radio" aria-checked={format === f.id} disabled={busy} onclick={() => (format = f.id)}>
					<span class="ico"><f.icon /></span>
					<span class="grow">
						<span class="t">{f.title}</span>
						<span class="d">{f.desc}</span>
					</span>
				</button>
			{/each}
		</div>
		{#if format === 'pdf'}
			<div class="opts">
				<div class="field">
					<span class="label">Pages</span>
					<div class="choices" role="radiogroup" aria-label="Pages">
						{#each layouts as l (l.id)}
							<button class="choice" class:on={layout === l.id} role="radio" aria-checked={layout === l.id} onclick={() => (layout = l.id)}>
								<b>{l.label}</b><span>{l.hint}</span>
							</button>
						{/each}
					</div>
				</div>
				<div class="field">
					<span class="label">Engine</span>
					<div class="seg sm" role="radiogroup" aria-label="Engine">
						<button class:on={engine === 'builtin'} role="radio" aria-checked={engine === 'builtin'} disabled={builtinOff} onclick={() => setEngine('builtin')}>Built-in</button>
						<button
							class:on={engine === 'chromium'}
							role="radio"
							aria-checked={engine === 'chromium'}
							disabled={!engines?.chromium}
							data-tip={engines?.chromium ? `Prints with ${engines.chromium} (${engines.chromiumPath})` : 'Install Chrome or Edge to use this'}
							onclick={() => setEngine('chromium')}>Chromium-accurate</button
						>
					</div>
					<span class="xs subtle">
						{#if engine === 'chromium'}
							Prints with {engines?.chromium ?? 'Chrome'} using your print styles. Motion is shown in its final state.
						{:else if builtinOff}
							The built-in engine needs macOS. Install Chrome or Edge to export PDFs here.
						{:else}
							Drawn by the system webview at {ctx.width}px wide, exactly as the preview shows it.
						{/if}
					</span>
				</div>
			</div>
		{:else if format === 'png'}
			<div class="opts">
				<div class="field">
					<span class="label">Show</span>
					<div class="choices" role="radiogroup" aria-label="Show">
						{#each pngs as c (c.id)}
							<button class="choice" class:on={png === c.id} role="radio" aria-checked={png === c.id} disabled={c.disabled} onclick={() => (png = c.id)}>
								<b>{c.label}</b><span>{c.hint}</span>
							</button>
						{/each}
					</div>
				</div>
				<div class="field">
					<span class="label">Resolution</span>
					<div class="seg sm" role="radiogroup" aria-label="Resolution">
						{#each [1, 2, 3] as n (n)}
							<button class:on={scale === n} role="radio" aria-checked={scale === n} onclick={() => (scale = n)}>{n}×</button>
						{/each}
					</div>
				</div>
				{#if builtinOff}<div class="callout warning small">PNG export needs macOS for now.</div>{/if}
			</div>
		{/if}
	{/if}
	{#snippet foot()}
		{#if done}
			<button class="btn" onclick={reveal} data-tip="Show the exported file in Finder"><FolderOpen />Reveal in Finder</button>
			<button class="btn primary" onclick={onclose}>Done</button>
		{:else}
			<button class="btn" onclick={onclose} disabled={busy}>Cancel</button>
			<button class="btn primary" onclick={run} disabled={busy || !canRun}>{busy ? 'Exporting…' : 'Export…'}</button>
		{/if}
	{/snippet}
</Modal>

<style>
	.formats {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.fmt {
		display: flex;
		gap: 12px;
		align-items: flex-start;
		padding: 12px 14px;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		background: var(--surface);
		text-align: left;
		cursor: pointer;
		color: var(--text);
	}
	.fmt:hover:not(:disabled) {
		border-color: var(--border-strong);
	}
	.fmt.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.fmt:disabled {
		opacity: 0.55;
		cursor: default;
	}
	.ico {
		width: 32px;
		height: 32px;
		border-radius: 8px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
		flex: none;
	}
	.ico :global(svg) {
		width: 16px;
		height: 16px;
	}
	.t {
		display: block;
		font-weight: 600;
		font-size: 13px;
	}
	.d {
		display: block;
		font-size: 12px;
		color: var(--text-3);
		margin-top: 2px;
	}
	.opts {
		display: flex;
		flex-direction: column;
		gap: 14px;
		margin-top: 16px;
	}
	.opts .field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		align-items: flex-start;
	}
	.choices {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 6px;
		width: 100%;
	}
	.choice {
		display: flex;
		flex-direction: column;
		gap: 2px;
		text-align: left;
		padding: 8px 10px;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		background: var(--surface);
		color: var(--text);
		cursor: pointer;
		font-size: 12.5px;
	}
	.choice span {
		font-size: 11.5px;
		color: var(--text-3);
	}
	.choice.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent-soft);
	}
	.choice:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.result {
		display: flex;
		gap: 12px;
		align-items: center;
	}
	.ok {
		color: var(--success);
		display: grid;
	}
	.warn {
		margin-top: 12px;
	}
	.warn ul {
		margin: 0;
		padding-left: 16px;
	}
</style>
