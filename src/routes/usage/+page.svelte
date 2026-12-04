<script lang="ts">
	import { Activity, Download, MessagesSquare, RefreshCw } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
	import { inApp, usageRecent, type UsageRow } from '#lib/ipc/llm.ts';
	import { ago, count, ms, usd } from '#lib/settings/format.ts';

	let rows = $state<UsageRow[]>([]);
	let loaded = $state(false);
	let error = $state<string | null>(null);

	async function load() {
		if (!inApp()) {
			loaded = true;
			return;
		}
		try {
			rows = await usageRecent({ limit: 200 });
			error = null;
		} catch (e) {
			error = (e as Error).message;
		}
		loaded = true;
	}

	onMount(load);

	const totals = $derived.by(() => {
		let prompt = 0,
			completion = 0,
			cost = 0,
			estimated = false;
		for (const r of rows) {
			prompt += r.promptTokens ?? 0;
			completion += r.completionTokens ?? 0;
			cost += r.costUsd ?? 0;
			estimated ||= r.estimated;
		}
		return { prompt, completion, cost, estimated };
	});
</script>

<PageFrame>
	<PageHead title="Usage">
		Tokens come from the usage each provider reports. Calls where a provider reports nothing are estimated locally and marked est.
		Prompts and replies are never stored here.
		{#snippet actions()}
			<button class="btn" onclick={load} data-tip="Reload the numbers"><RefreshCw />Refresh</button>
			<button class="btn" disabled data-tip="Export the log as CSV · coming soon"><Download />Export CSV</button>
		{/snippet}
	</PageHead>

	{#if error}
		<div class="callout danger small">{error}</div>
	{:else if loaded && rows.length === 0}
		<div class="card">
			<EmptyState icon={Activity} title="No requests yet">
				Every model call is logged here with tokens, latency and cost once a provider is connected.
				{#snippet actions()}<a class="btn" href="/dev/chat"><MessagesSquare />Open scratch chat</a>{/snippet}
			</EmptyState>
		</div>
	{:else if rows.length}
		<div class="row small muted" style="gap:18px">
			<span><b class="mono">{rows.length}</b> recent requests</span>
			<span><b class="mono">{count(totals.prompt)}</b> in · <b class="mono">{count(totals.completion)}</b> out{totals.estimated ? ' (some est.)' : ''}</span>
			<span><b class="mono">{usd(totals.cost)}</b> priced</span>
		</div>
		<div class="card" style="overflow:hidden">
			<div class="scroll">
				<table class="table usage">
					<thead>
						<tr>
							<th>When</th>
							<th>Purpose</th>
							<th>Provider · model</th>
							<th class="num">In</th>
							<th class="num">Out</th>
							<th class="num">Cached</th>
							<th class="num">TTFT</th>
							<th class="num">Latency</th>
							<th>Status</th>
							<th class="num">Cost</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.id)}
							<tr data-usage-status={r.status}>
								<td class="small nowrap" title={new Date(r.at).toLocaleString()}>{ago(r.at)}</td>
								<td><span class="badge">{r.purpose}</span></td>
								<td class="small"><span class="muted">{r.providerName} ·</span> <span class="mono">{r.model}</span></td>
								<td class="num mono small">{count(r.promptTokens)}{#if r.estimated && r.promptTokens != null}<span class="est">est.</span>{/if}</td>
								<td class="num mono small">{count(r.completionTokens)}</td>
								<td class="num mono small">{count(r.cachedTokens)}</td>
								<td class="num mono small">{ms(r.ttftMs)}</td>
								<td class="num mono small">{ms(r.latencyMs)}</td>
								<td class="small nowrap">
									{#if r.status === 'ok'}<span class="badge success">ok</span>
									{:else if r.status === 'cancelled'}<span class="badge warning">stopped</span>
									{:else}<span class="badge danger" title={r.errorCode ?? ''}>{r.errorCode ?? 'error'}{r.httpStatus ? ` · ${r.httpStatus}` : ''}</span>{/if}
									{#if r.retries}<span class="xs subtle">· {r.retries} retr{r.retries > 1 ? 'ies' : 'y'}</span>{/if}
								</td>
								<td class="num mono small">{usd(r.costUsd)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
		<p class="xs subtle">Showing the latest 200 calls. Daily charts, filters and CSV export arrive in M14.</p>
	{/if}
</PageFrame>

<style>
	.num {
		text-align: right;
		white-space: nowrap;
	}
	.nowrap {
		white-space: nowrap;
	}
	.est {
		margin-left: 4px;
		font-size: 10px;
		color: var(--warning);
	}
</style>
