<script lang="ts">
	/** Settings → Storage: where things live, how big they are, and history cleanup. */
	import { Brush, FolderOpen, RefreshCw } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { bytes } from '#lib/projects/meta.ts';
	import { storageClean, storageReport, storageReveal, type StorageReport } from '#lib/ipc/usage.ts';

	let report = $state<StorageReport | null>(null);
	let error = $state<string | null>(null);
	let cleaning = $state(false);

	async function load() {
		if (!isTauri()) return;
		try {
			report = await storageReport();
			error = null;
		} catch (e) {
			error = (e as Error).message;
		}
	}
	onMount(load);

	const parts = $derived(
		report
			? [
					{ key: 'projects', label: 'Projects', n: report.projectsBytes, color: 'var(--accent)' },
					{ key: 'history', label: 'Revision history', n: report.historyBytes, color: 'var(--comment)' },
					{ key: 'library', label: 'Design systems & library', n: report.libraryBytes, color: 'var(--success)' },
					{ key: 'db', label: 'Database', n: report.databaseBytes, color: 'var(--warning)' },
					{ key: 'other', label: 'Logs & other', n: report.otherBytes, color: 'var(--text-3)' }
				]
			: []
	);
	const total = $derived(parts.reduce((a, p) => a + p.n, 0));
	const home = (p: string) => p.replace(/^\/Users\/[^/]+/, '~');

	async function reveal(which: 'projects' | 'app') {
		try {
			await storageReveal(which);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function clean() {
		cleaning = true;
		try {
			const r = await storageClean();
			toasts.show(r.removed ? `Removed ${r.removed} unused file${r.removed === 1 ? '' : 's'} · ${bytes(r.freedBytes)} freed` : 'Nothing to clean up', 'success');
			await load();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
		cleaning = false;
	}
</script>

{#if error}
	<div class="callout danger small">{error}</div>
{/if}
<div class="card" data-testid="storage">
	<div class="set-row">
		<div class="lbl"><b>Projects folder</b><span class="path mono" title={report?.projectsDir}>{report ? home(report.projectsDir) : '—'}</span></div>
		<div class="ctl"><button class="btn sm" onclick={() => reveal('projects')} disabled={!report}><FolderOpen />Reveal in Finder</button></div>
	</div>
	<div class="set-row">
		<div class="lbl"><b>App data</b><span class="path mono" title={report?.appDir}>{report ? home(report.appDir) : '—'}</span></div>
		<div class="ctl"><button class="btn sm" onclick={() => reveal('app')} disabled={!report}><FolderOpen />Reveal in Finder</button></div>
	</div>
	<div class="set-row stack">
		<div class="row"><b class="grow">Disk usage</b><span class="small muted" data-testid="storage-total">{report ? bytes(total) : '—'}</span><button class="btn ghost icon sm" aria-label="Recount" data-tip="Recount" onclick={load}><RefreshCw /></button></div>
		<div class="usage-bar" role="img" aria-label="Disk usage by kind">
			{#each parts as p (p.key)}
				{#if p.n > 0}<span style:width="{Math.max(0.5, (p.n / (total || 1)) * 100)}%" style:background={p.color}></span>{/if}
			{/each}
		</div>
		<div class="legend small muted">
			{#each parts as p (p.key)}
				<span class="row" data-part={p.key}><span class="dot" style:background={p.color}></span>{p.label} {bytes(p.n)}</span>
			{/each}
		</div>
	</div>
	<div class="set-row">
		<div class="lbl">
			<b>Unused history files</b>
			<span data-testid="storage-unused">
				{#if report}{report.unusedBlobs
						? `${report.unusedBlobs.toLocaleString()} file${report.unusedBlobs === 1 ? '' : 's'} (${bytes(report.unusedBytes)}) no revision uses any more, left behind by deleted projects.`
						: 'Every stored file belongs to a revision.'}{:else}—{/if}
			</span>
		</div>
		<div class="ctl"><button class="btn sm" onclick={clean} disabled={!report || cleaning || !report.unusedBlobs}><Brush />Clean up</button></div>
	</div>
	<div class="set-row">
		<div class="lbl"><b>Usage log</b><span>{report ? `${report.usageRows.toLocaleString()} request${report.usageRows === 1 ? '' : 's'} recorded.` : '—'} Retention is under Privacy & network.</span></div>
	</div>
</div>

<style>
	.set-row {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--border);
	}
	.set-row:last-child {
		border-bottom: 0;
	}
	.set-row.stack {
		flex-direction: column;
		align-items: stretch;
		gap: 10px;
	}
	.lbl {
		flex: 1;
		min-width: 0;
	}
	.lbl b {
		display: block;
		font-weight: 560;
	}
	.lbl span {
		font-size: 12px;
		color: var(--text-3);
	}
	.path {
		display: inline-block;
		margin-top: 6px;
		padding: 2px 6px;
		border-radius: 5px;
		background: var(--surface-2);
		font-size: 11.5px;
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ctl {
		flex: none;
		display: flex;
		gap: 8px;
	}
	.usage-bar {
		display: flex;
		height: 10px;
		gap: 2px;
		border-radius: 99px;
		overflow: hidden;
		background: var(--surface-2);
	}
	.usage-bar span {
		display: block;
		height: 100%;
	}
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 16px;
	}
	.legend .row {
		gap: 6px;
	}
</style>
