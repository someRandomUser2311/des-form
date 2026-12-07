<script lang="ts">
	/** Settings → Storage: where things live, how big they are, and history cleanup. */
	import { Brush, FolderInput, FolderOpen, KeyRound, RefreshCw, RotateCcw } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { bytes } from '#lib/projects/meta.ts';
	import { storageClean, storageReport, storageReveal, type StorageReport } from '#lib/ipc/usage.ts';
	import { appSettings, setSecretsDir } from '#lib/ipc/llm.ts';
	import { pickFolder, revealPath } from '#lib/ipc/projects.ts';

	let secretsFile = $state<string | null>(null);
	let secretsCustom = $state(false);
	let movingKeys = $state(false);

	let report = $state<StorageReport | null>(null);
	let error = $state<string | null>(null);
	let cleaning = $state(false);

	async function load() {
		if (!isTauri()) return;
		try {
			const [r, s] = await Promise.all([storageReport(), appSettings()]);
			report = r;
			secretsFile = s.secretsFile;
			secretsCustom = s.secretsCustom;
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

	/** Move the encrypted key file to a chosen folder, or back to app data (`default`). */
	async function moveKeys(to: 'pick' | 'default') {
		let dir: string | null = null;
		if (to === 'pick') {
			dir = await pickFolder('Folder for the encrypted API key file');
			if (!dir) return;
		}
		movingKeys = true;
		try {
			secretsFile = await setSecretsDir(dir);
			secretsCustom = dir != null;
			toasts.show(`API keys moved to ${home(secretsFile)}`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
		movingKeys = false;
	}

	async function revealKeys() {
		if (!secretsFile) return;
		try {
			await revealPath(secretsFile);
		} catch {
			toasts.show('No key file yet: it is created when you save a provider with a key', 'info');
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
	<div class="set-row" data-testid="secrets-file">
		<div class="lbl">
			<b class="row" style="gap:6px"><KeyRound class="icon-sm" />API keys</b>
			{#if secretsFile}
				<span class="path mono" title={secretsFile}>{home(secretsFile)}</span>
				<span class="xs subtle">Encrypted by Kiln, readable only by your user account.{secretsCustom ? ' In a folder you chose.' : ''} Avoid synced folders (iCloud Drive, Dropbox).</span>
			{:else}
				<span class="xs subtle">{report ? 'Kept in memory only (debug run)' : '—'}</span>
			{/if}
		</div>
		<div class="ctl row" style="gap:6px">
			<button class="btn sm" onclick={revealKeys} disabled={!secretsFile}><FolderOpen />Reveal</button>
			<button class="btn sm" onclick={() => moveKeys('pick')} disabled={!secretsFile || movingKeys} data-tip="Move the key file to another folder"><FolderInput />Change folder…</button>
			{#if secretsCustom}
				<button class="btn ghost sm" onclick={() => moveKeys('default')} disabled={movingKeys} data-tip="Move the key file back to the app data folder"><RotateCcw />Use default</button>
			{/if}
		</div>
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
