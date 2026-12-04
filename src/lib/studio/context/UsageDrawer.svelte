<!-- This chat's usage (requirements TU-3): totals, tokens by role and each request. -->
<script lang="ts">
	import { Activity, ArrowRight, X } from '@lucide/svelte';
	import { chatUsage, type ChatUsageInfo } from '#lib/ipc/context.ts';
	import { roleClass, roleName, type AgentRole } from '#lib/ipc/roles.ts';
	import { formatTokens } from '#lib/studio/chat/transcript.ts';

	interface Props {
		open: boolean;
		projectId: string;
		/** Bumped when a run or compaction changes the numbers. */
		version: number;
		onclose: () => void;
	}

	let { open, projectId, version, onclose }: Props = $props();
	let info = $state<ChatUsageInfo | null>(null);
	let error = $state<string | null>(null);

	$effect(() => {
		if (!open) return;
		void version;
		const pid = projectId;
		chatUsage(pid)
			.then((u) => {
				if (pid === projectId) {
					info = u;
					error = null;
				}
			})
			.catch((e: Error) => (error = e.message));
	});

	const t = $derived(info?.totals);
	const total = $derived(t ? t.promptTokens + t.completionTokens : 0);
	const maxRole = $derived(Math.max(1, ...(t?.byRole.map((r) => r.tokens) ?? [])));
	const ROLE_COLORS: Record<string, string> = {
		lead: 'var(--accent)',
		editor: 'var(--success)',
		vision: 'var(--warning)',
		motion: '#9b4dea'
	};

	function money(n: number): string {
		return n < 0.01 && n > 0 ? '<$0.01' : `$${n.toFixed(2)}`;
	}
	function clock(ms: number): string {
		return new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' });
	}
	const role = (r: string | null) => (r ?? 'other') as AgentRole;
	const roleLabel = (r: string | null) => (r === 'utility' ? 'Utility' : r === 'other' || !r ? 'Other' : roleName(r as AgentRole));
</script>

<svelte:window onkeydown={(e) => open && e.key === 'Escape' && onclose()} />

<div class="drawer" class:open aria-hidden={!open} inert={!open} role="dialog" aria-label="Usage for this chat">
	<div class="head">
		<span class="icon-sm"><Activity /></span><h3>Usage · this chat</h3><span class="spacer"></span>
		<button class="btn ghost icon sm" aria-label="Close" data-tip="Close  Esc" onclick={onclose}><X /></button>
	</div>
	<div class="body">
		{#if error}
			<div class="callout danger small">{error}</div>
		{:else if t && info}
			<div class="kpis">
				<div class="kpi" data-kpi="tokens">
					<span class="xs subtle">Tokens</span><b>{formatTokens(total)}</b>
					<span class="xs muted">{formatTokens(t.promptTokens)} in · {formatTokens(t.completionTokens)} out · {formatTokens(t.cachedTokens)} cached</span>
				</div>
				<div class="kpi" data-kpi="requests">
					<span class="xs subtle">Requests</span><b>{t.requests}</b>
					<span class="xs muted">
						{t.retried ? `${t.retried} retried` : 'none retried'}{t.errors ? ` · ${t.errors} failed` : ''}{t.estimated ? ` · ${t.estimated} est.` : ''}
					</span>
				</div>
				<div class="kpi" data-kpi="cost">
					<span class="xs subtle">Est. cost</span><b>{t.costUsd != null ? money(t.costUsd) : '—'}</b>
					<span class="xs muted">{t.unpriced ? `${t.unpriced} without prices · Settings → Models` : 'from your model prices'}</span>
				</div>
				<div class="kpi" data-kpi="compactions">
					<span class="xs subtle">Compactions</span><b>{info.compactions}</b>
					<span class="xs muted">
						{info.autoCompactions ? `${info.autoCompactions} automatic · ` : ''}{info.settings.autoCompact ? `auto at ${info.settings.compactAt}%` : 'auto off'}
					</span>
				</div>
			</div>

			{#if t.byRole.length}
				<div class="col">
					<b class="small">By role</b>
					{#each t.byRole as r (r.role)}
						<div class="by-role small">
							<span class="role-chip {roleClass(role(r.role))}">{roleLabel(r.role)}</span>
							<div class="hbar"><span style:width="{(r.tokens / maxRole) * 100}%" style:background={ROLE_COLORS[r.role] ?? 'var(--text-3)'}></span></div>
							<span class="mono xs num">{formatTokens(r.tokens)}</span>
						</div>
					{/each}
				</div>
			{/if}

			<div class="col">
				<b class="small">Requests</b>
				{#if info.recent.length}
					<table class="table small">
						<thead><tr><th>Time</th><th>Role</th><th class="r">In / out</th><th>Status</th></tr></thead>
						<tbody>
							{#each info.recent as u (u.id)}
								<tr>
									<td class="mono xs" title={u.model}>{clock(u.at)}</td>
									<td><span class="role-chip {roleClass(role(u.role))}" title={u.purpose}>{roleLabel(u.role)}</span></td>
									<td class="mono xs r">
										{u.promptTokens != null ? formatTokens(u.promptTokens) : '—'} / {u.completionTokens != null ? formatTokens(u.completionTokens) : '—'}{u.estimated ? ' est.' : ''}
									</td>
									<td>
										{#if u.status === 'ok'}
											<span class="badge {u.retries ? 'warning' : 'success'}">{u.httpStatus ?? 200}{u.retries ? ` · ${u.retries} retr${u.retries === 1 ? 'y' : 'ies'}` : ''}</span>
										{:else if u.status === 'cancelled'}
											<span class="badge">Stopped</span>
										{:else}
											<span class="badge danger">{u.httpStatus ?? u.errorCode ?? 'error'}</span>
										{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{:else}
					<p class="small subtle">No requests yet.</p>
				{/if}
			</div>
			<p class="xs subtle">Counts come from the usage your providers report. Prompt and reply text are not stored.</p>
		{/if}
	</div>
	<div class="card-foot">
		<span class="xs subtle truncate">{info?.chat.title ?? ''} · this chat</span>
		<a class="btn sm" href="/usage" onclick={onclose} data-tip="Usage across every project, by day, model and role">Open full usage<ArrowRight size={14} /></a>
	</div>
</div>

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--border);
	}
	.head h3 {
		margin: 0;
	}
	.body {
		flex: 1;
		overflow: auto;
		padding: 16px;
		display: flex;
		flex-direction: column;
		gap: 16px;
	}
	.kpis {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
	}
	.col {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.by-role {
		display: grid;
		grid-template-columns: 90px 1fr 52px;
		align-items: center;
		gap: 8px;
	}
	.by-role .role-chip {
		justify-content: center;
	}
	.num,
	.r {
		text-align: right;
		white-space: nowrap;
	}
	td:first-child {
		white-space: nowrap;
	}
	.card-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
</style>
