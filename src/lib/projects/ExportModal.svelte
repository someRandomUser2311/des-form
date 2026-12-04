<script lang="ts">
	import { CircleCheck, FileArchive, FileCode, FileImage, FileText, FolderOpen, TriangleAlert } from '@lucide/svelte';
	import type { Component } from 'svelte';
	import {
		exportHtml,
		exportZip,
		pickSavePath,
		revealPath,
		type ExportOutcome,
		type ProjectInfo
	} from '#lib/ipc/projects.ts';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { bytes, exportName } from './meta.ts';

	interface Props {
		target: ProjectInfo | null;
		onclose: () => void;
	}

	let { target, onclose }: Props = $props();

	type Format = 'html' | 'zip';
	const FORMATS: { id: Format | 'pdf' | 'png'; title: string; desc: string; icon: Component; ready: boolean }[] = [
		{ id: 'html', title: 'Single HTML file', desc: 'CSS, scripts, images and fonts inlined. Opens anywhere, no folder needed.', icon: FileCode, ready: true },
		{ id: 'zip', title: 'ZIP of the folder', desc: 'The project folder as it is — hand it to a developer or host it.', icon: FileArchive, ready: true },
		{ id: 'pdf', title: 'PDF', desc: 'One page per slide for decks. Coming in a later milestone.', icon: FileText, ready: false },
		{ id: 'png', title: 'PNG', desc: 'Full-page or selection screenshots. Coming in a later milestone.', icon: FileImage, ready: false }
	];

	let format = $state<Format>('html');
	let busy = $state(false);
	let done = $state<ExportOutcome | null>(null);

	$effect(() => {
		if (target) done = null;
	});

	async function run() {
		if (!target || busy) return;
		const ext = format === 'html' ? 'html' : 'zip';
		const path = await pickSavePath(exportName(target, ext), format === 'html' ? 'HTML' : 'ZIP archive', [ext]);
		if (!path) return;
		busy = true;
		try {
			done = format === 'html' ? await exportHtml(target.project.id, path) : await exportZip(target.project.id, path);
		} catch (e) {
			toasts.show(`Export failed: ${(e as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}

	function reveal() {
		if (done) void revealPath(done.path).catch((e) => toasts.show((e as Error).message, 'error'));
	}
</script>

<Modal open={!!target} title="Export" subtitle={target?.project.name} width={500} {busy} {onclose}>
	{#if done}
		<div class="result">
			<span class="ok"><CircleCheck /></span>
			<div class="grow" style="min-width:0">
				<div style="font-weight:600">Exported {done.files} {done.files === 1 ? 'file' : 'files'} · {bytes(done.bytes)}</div>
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
				<button
					class="fmt"
					class:on={format === f.id}
					role="radio"
					aria-checked={format === f.id}
					disabled={!f.ready || busy}
					onclick={() => f.ready && (format = f.id as Format)}
				>
					<span class="ico"><f.icon /></span>
					<span class="grow">
						<span class="t">{f.title}</span>
						<span class="d">{f.desc}</span>
					</span>
				</button>
			{/each}
		</div>
	{/if}
	{#snippet foot()}
		{#if done}
			<button class="btn" onclick={reveal} data-tip="Show the exported file in Finder"><FolderOpen />Reveal in Finder</button>
			<button class="btn primary" onclick={onclose}>Done</button>
		{:else}
			<button class="btn" onclick={onclose} disabled={busy}>Cancel</button>
			<button class="btn primary" onclick={run} disabled={busy}>{busy ? 'Exporting…' : 'Export…'}</button>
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
