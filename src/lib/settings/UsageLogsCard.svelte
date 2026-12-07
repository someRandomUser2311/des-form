<script lang="ts">
	/** Privacy → Usage logs: what's recorded, how long it's kept, and clearing it. */
	import { ArrowUpRight, ChartColumn, Trash2 } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { pickSavePath } from '#lib/ipc/projects.ts';
	import { clearUsage, exportUsageCsv, setUsageSettings, storageReport, usageSettings, type UsageSettings } from '#lib/ipc/usage.ts';

	const KEEP: [number, string][] = [
		[3, '3 months'],
		[6, '6 months'],
		[12, '12 months'],
		[0, 'Forever']
	];

	let settings = $state<UsageSettings | null>(null);
	let confirming = $state(false);
	let csvFirst = $state(false);
	let busy = $state(false);
	let rows = $state<number | null>(null);

	onMount(async () => {
		if (!isTauri()) return;
		try {
			settings = await usageSettings();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	});

	async function setRetention(months: number) {
		if (!settings) return;
		const shorter = months !== 0 && (settings.retentionMonths === 0 || months < settings.retentionMonths);
		try {
			settings = await setUsageSettings({ ...settings, retentionMonths: months });
			toasts.show(months ? `Usage logs kept for ${months} months${shorter ? '; older rows removed' : ''}` : 'Usage logs kept forever', 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function openClear() {
		csvFirst = false;
		rows = null;
		confirming = true;
		try {
			rows = (await storageReport()).usageRows;
		} catch {
			rows = null;
		}
	}

	async function clear() {
		busy = true;
		try {
			if (csvFirst) {
				const path = await pickSavePath(`kiln-usage-${new Date().toISOString().slice(0, 10)}.csv`, 'CSV', ['csv']);
				if (!path) {
					busy = false;
					return;
				}
				await exportUsageCsv({ days: 0 }, path);
			}
			const n = await clearUsage();
			toasts.show(`Usage logs cleared (${n.toLocaleString()} request${n === 1 ? '' : 's'})`, 'success');
			confirming = false;
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
		busy = false;
	}
</script>

<div class="card" data-testid="usage-logs">
	<div class="card-head">
		<span class="icon-sm muted"><ChartColumn /></span>
		<h3 class="grow">Usage logs</h3>
		<a class="btn ghost sm" href="/usage">Open Usage<ArrowUpRight /></a>
	</div>
	<div class="set-row">
		<div class="lbl">
			<b>What's recorded</b><span>For every model call: time, project, chat, role, model, token counts, timings, status and estimated cost. Never prompts, replies or keys.</span>
		</div>
	</div>
	<div class="set-row">
		<div class="lbl"><b>Keep usage logs for</b><span>Older rows are removed at startup and when you shorten this.</span></div>
		<div class="ctl">
			<select class="select keep" aria-label="Keep usage logs for" disabled={!settings} value={settings?.retentionMonths ?? 12} onchange={(e) => setRetention(Number(e.currentTarget.value))}>
				{#each KEEP as [m, label] (m)}<option value={m}>{label}</option>{/each}
			</select>
		</div>
	</div>
	<div class="set-row">
		<div class="lbl"><b>Clear usage logs</b><span>Deletes all recorded usage. Totals on the Usage page start from zero.</span></div>
		<div class="ctl"><button class="btn sm danger" onclick={openClear} disabled={!settings}><Trash2 />Clear…</button></div>
	</div>
</div>

<Modal open={confirming} title="Clear usage logs?" width={440} {busy} onclose={() => (confirming = false)}>
	<p class="muted">
		This permanently deletes {rows == null ? 'every' : `${rows.toLocaleString()}`} recorded request{rows === 1 ? '' : 's'}. It doesn't touch projects, chats or revisions, and can't be undone.
	</p>
	<label class="check small csv"><input type="checkbox" bind:checked={csvFirst} />Export a CSV first</label>
	{#snippet foot()}
		<button class="btn" onclick={() => (confirming = false)} disabled={busy}>Cancel</button>
		<button class="btn danger solid" onclick={clear} disabled={busy}>Delete logs</button>
	{/snippet}
</Modal>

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
	.ctl {
		flex: none;
		display: flex;
		gap: 8px;
	}
	.keep {
		width: 160px;
	}
	.csv {
		margin-top: 12px;
	}
</style>
