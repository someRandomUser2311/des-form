<script lang="ts">
	/**
	 * Usage (requirements TU-4): every model call with provider-reported tokens,
	 * filters, tokens per day, breakdowns, a paged request log and CSV export.
	 * Costs come only from the prices you set per model.
	 */
	import {
		Activity,
		ArrowLeftRight,
		ArrowUpRight,
		ChartColumn,
		ChevronLeft,
		ChevronRight,
		CircleStop,
		Clock,
		Coins,
		CornerDownRight,
		Download,
		Info,
		Lock,
		MessageSquare,
		MessagesSquare,
		OctagonAlert,
		Pencil,
		Receipt,
		RefreshCw,
		SearchX,
		Table2,
		Tag,
		Timer,
		TriangleAlert,
		X
	} from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { pickSavePath } from '#lib/ipc/projects.ts';
	import { roleName } from '#lib/ipc/roles.ts';
	import {
		budgetStatus,
		DEFAULT_BUDGET,
		exportUsageCsv,
		setUsageSettings,
		usageEntries,
		usageSettings,
		type Budget,
		type BudgetStatus,
		type UsageEntry,
		type UsageSettings
	} from '#lib/ipc/usage.ts';
	import UsageChart from '#lib/usage/UsageChart.svelte';
	import {
		applyFilters,
		chatLabel,
		groupBy,
		modelKey,
		money,
		NO_FILTERS,
		options,
		perDay,
		projectLabel,
		purposeLabel,
		RANGES,
		roleKey,
		short,
		toQuery,
		totals,
		type Filters,
		type Group
	} from '#lib/usage/report.ts';

	const PER = 20;

	let all = $state<UsageEntry[]>([]);
	let loaded = $state(false);
	let error = $state<string | null>(null);
	let f = $state<Filters>({ ...NO_FILTERS });
	let view = $state<'chart' | 'table'>('chart');
	let tab = $state<'model' | 'role' | 'project' | 'chat'>('model');
	let page = $state(0);
	let open = $state<UsageEntry | null>(null);
	let settings = $state<UsageSettings | null>(null);
	let status = $state<BudgetStatus | null>(null);
	let editing = $state<{ limit: string; perProject: boolean; warnPct: number } | null>(null);
	let saving = $state(false);

	async function load() {
		if (!isTauri()) {
			loaded = true;
			return;
		}
		try {
			// Load the longest range once; the page filters locally.
			const [rows, s, b] = await Promise.all([usageEntries(90), usageSettings(), budgetStatus()]);
			all = rows.sort((a, b) => b.row.at - a.row.at);
			settings = s;
			status = b;
			error = null;
		} catch (e) {
			error = (e as Error).message;
		}
		loaded = true;
	}
	onMount(load);

	const rows = $derived(applyFilters(all, f));
	const t = $derived(totals(rows));
	const days = $derived(perDay(rows, f.days));
	const opts = $derived(options(applyFilters(all, { ...NO_FILTERS, days: f.days }), f.projectId));
	const filtered = $derived(!!(f.projectId || f.model || f.role));
	const tokenTotal = $derived(t.input + t.cached + t.output);
	const pages = $derived(Math.max(1, Math.ceil(rows.length / PER)));
	const shown = $derived(rows.slice(page * PER, page * PER + PER));

	const byModel = $derived(groupBy(rows, modelKey, (e) => [e.row.model, e.row.providerName]));
	const byRole = $derived(groupBy(rows, roleKey, (e) => [roleLabel(roleKey(e)), '']));
	const byProject = $derived(groupBy(rows, (e) => e.row.projectId ?? '', (e) => [projectLabel(e), '']));
	const byChat = $derived(groupBy(rows, (e) => e.row.chatId ?? `p:${e.row.purpose}`, (e) => [chatLabel(e), projectLabel(e)]));
	const roleMax = $derived(Math.max(1, ...byRole.map((g) => g.tokens)));
	const roleSum = $derived(byRole.reduce((a, g) => a + g.tokens, 0) || 1);
	const projectName = $derived(opts.projects.find((p) => p.id === f.projectId)?.name ?? '');
	const projectChats = $derived(f.projectId ? groupBy(applyFilters(all, { ...f, chatId: null }), (e) => e.row.chatId ?? '', (e) => [chatLabel(e), '']) : []);

	// Back to the first page whenever the filters change.
	$effect(() => {
		void rows;
		page = 0;
	});

	function set<K extends keyof Filters>(k: K, v: Filters[K]) {
		f = { ...f, [k]: v, ...(k === 'projectId' ? { chatId: null } : {}) };
	}
	const clear = () => (f = { ...NO_FILTERS, days: f.days });
	const pick = (v: string) => (v === '' ? null : v);

	function filterProject(g: Group) {
		set('projectId', g.key || null);
		window.scrollTo({ top: 0, behavior: 'smooth' });
		toasts.show(`Showing ${g.label}`);
	}

	const ROLE_SLOT: Record<string, string> = { lead: '--s1', editor: '--s2', vision: '--s3', motion: '--s4', utility: '--s5' };
	const roleColor = (k: string) => `var(${ROLE_SLOT[k] ?? '--text-3'})`;
	const roleLabel = (k: string) => (k === 'other' ? 'No role' : roleName(k as never));

	function when(at: number): string {
		const d = new Date(at);
		const today = d.toDateString() === new Date().toDateString();
		const hm = d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
		return `${today ? 'Today' : d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })} ${hm}`;
	}
	const secs = (ms: number | null | undefined, digits = 2) => (ms ? `${(ms / 1000).toFixed(digits)}s` : '—');
	const share = (v: number, total: number) => (total ? (v / total) * 100 : 0);

	async function exportCsv() {
		const stamp = new Date().toISOString().slice(0, 10);
		try {
			const path = await pickSavePath(`kiln-usage-${stamp}.csv`, 'CSV', ['csv']);
			if (!path) return;
			const n = await exportUsageCsv(toQuery(f), path);
			toasts.show(`Exported ${n.toLocaleString()} request${n === 1 ? '' : 's'} to ${path.split('/').pop()}`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	// Soft limit
	const budget = $derived(settings?.budget ?? null);
	const used = $derived(status?.usedUsd ?? 0);

	function editBudget() {
		const b = budget ?? DEFAULT_BUDGET;
		editing = { limit: String(b.limitUsd ?? ''), perProject: b.perProject, warnPct: b.warnPct };
	}

	async function saveBudget(next: Budget | null) {
		if (!settings) return;
		saving = true;
		try {
			settings = await setUsageSettings({ ...settings, budget: next });
			status = await budgetStatus();
			editing = null;
			toasts.show(next ? 'Soft limit saved' : 'Soft limit removed', 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
		saving = false;
	}

	function submitBudget() {
		if (!editing) return;
		const limit = Number(editing.limit);
		if (!Number.isFinite(limit) || limit <= 0) {
			toasts.show('Set a limit above $0.', 'error');
			return;
		}
		void saveBudget({ limitUsd: limit, perProject: editing.perProject, warnPct: editing.warnPct });
	}

	function statusText(r: UsageEntry['row']): { cls: string; text: string } {
		if (r.status === 'cancelled') return { cls: '', text: 'Cancelled' };
		if (r.status === 'error') return { cls: 'danger', text: r.httpStatus ? String(r.httpStatus) : (r.errorCode ?? 'Error') };
		if (r.retries) return { cls: 'warning', text: `${r.httpStatus ?? 200} · retried ×${r.retries}` };
		return { cls: 'success', text: String(r.httpStatus ?? 200) };
	}
</script>

{#snippet roleChip(k: string)}
	<span class="role" style:--rc={roleColor(k)}><i></i>{roleLabel(k)}</span>
{/snippet}

{#snippet shareCell(v: number, total: number)}
	<div class="share"><div class="track"><div class="fill" style:width="{share(v, total)}%"></div></div><span class="xs subtle num pct">{Math.round(share(v, total))}%</span></div>
{/snippet}

{#snippet breakdown(first: string, groups: Group[], kind: 'model' | 'role' | 'project' | 'chat')}
	<table class="table" data-testid="bd-{kind}">
		<thead>
			<tr><th>{first}</th><th class="num">Requests</th><th class="num">Input</th><th class="num">Cached</th><th class="num">Output</th><th class="num">Cost</th><th>Share of tokens</th></tr>
		</thead>
		<tbody>
			{#each groups as g (g.key)}
				<tr class:clickable={kind === 'project'} onclick={kind === 'project' ? () => filterProject(g) : undefined}>
					<td>
						{#if kind === 'model'}
							<span class="mono model">{g.label}</span>{#if g.estimated}<span class="est">est.</span>{/if}
							<div class="xs subtle">{g.sub}{g.priced ? '' : ' · no price set'}</div>
						{:else if kind === 'role'}
							{@render roleChip(g.key)}
						{:else if kind === 'project'}
							<b class="small">{g.label}</b>
							<div class="xs subtle">{g.compactions} compaction{g.compactions === 1 ? '' : 's'}</div>
						{:else}
							<span class="small">{g.label}</span>
							<div class="xs subtle">{g.sub} · {g.compactions} compaction{g.compactions === 1 ? '' : 's'}</div>
						{/if}
					</td>
					<td class="num">{g.requests.toLocaleString()}</td>
					<td class="num">{short(g.input)}</td>
					<td class="num">{short(g.cached)}</td>
					<td class="num">{short(g.output)}</td>
					<td class="num">{g.priced ? money(g.cost) : '—'}</td>
					<td>{@render shareCell(g.tokens, tokenTotal)}</td>
				</tr>
			{/each}
		</tbody>
	</table>
{/snippet}

<div class="viz">
	<PageFrame>
		<PageHead title="Usage">
			Tokens come from the usage each provider reports. Calls where a provider reports nothing are estimated locally and marked
			<span class="est flat">est.</span> Prompts and replies are never stored here.
			{#snippet actions()}
				<a class="btn ghost" href="/settings#models" data-tip="Set a price per model"><Tag />Model prices</a>
				<button class="btn" onclick={load} data-tip="Reload the numbers" aria-label="Refresh"><RefreshCw /></button>
				<button class="btn" onclick={exportCsv} disabled={!rows.length} data-tip="Save the filtered log as CSV"><Download />Export CSV</button>
			{/snippet}
		</PageHead>

		{#if error}
			<div class="callout danger small">{error}</div>
		{:else if loaded && all.length === 0}
			<div class="card">
				<EmptyState icon={Activity} title="No requests yet">
					Every model call is logged here with tokens, latency and cost once a provider is connected.
					{#snippet actions()}<a class="btn" href="/dev/chat"><MessagesSquare />Open scratch chat</a>{/snippet}
				</EmptyState>
			</div>
		{:else if loaded}
			<div class="filters">
				<div class="seg sm" role="radiogroup" aria-label="Range">
					{#each RANGES as d (d)}
						<button class:on={f.days === d} role="radio" aria-checked={f.days === d} onclick={() => set('days', d)}>{d} days</button>
					{/each}
				</div>
				<select class="select" aria-label="Project" value={f.projectId ?? ''} onchange={(e) => set('projectId', pick(e.currentTarget.value))}>
					<option value="">All projects</option>
					{#each opts.projects as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
				</select>
				<select class="select" aria-label="Chat" disabled={!f.projectId} value={f.chatId ?? ''} onchange={(e) => set('chatId', pick(e.currentTarget.value))}>
					<option value="">All chats</option>
					{#each opts.chats as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
				</select>
				<select class="select" aria-label="Model" value={f.model ?? ''} onchange={(e) => set('model', pick(e.currentTarget.value))}>
					<option value="">All models</option>
					{#each opts.models as m (m)}<option value={m}>{m}</option>{/each}
				</select>
				<select class="select" aria-label="Role" value={f.role ?? ''} onchange={(e) => set('role', pick(e.currentTarget.value))}>
					<option value="">All roles</option>
					{#each opts.roles as r (r)}<option value={r}>{roleLabel(r)}</option>{/each}
				</select>
				{#if filtered}<button class="btn ghost sm" onclick={clear}><X />Clear filters</button>{/if}
			</div>

			<div class="kpis" data-testid="kpis">
				<div class="card kpi">
					<span class="k"><Coins />Total tokens</span><span class="v" data-testid="kpi-tokens">{short(tokenTotal)}</span>
					<span class="s"><b>{short(t.input)}</b> in · <b>{short(t.cached)}</b> cached · <b>{short(t.output)}</b> out</span>
				</div>
				<div class="card kpi">
					<span class="k"><ArrowLeftRight />Requests</span><span class="v" data-testid="kpi-requests">{t.requests.toLocaleString()}</span>
					<span class="s">{#if t.estimated}<b>{t.estimated}</b> with estimated tokens{:else}All counts provider-reported{/if}</span>
				</div>
				<div class="card kpi">
					<span class="k"><Receipt />Estimated cost</span><span class="v" data-testid="kpi-cost">{t.pricedModels ? money(t.cost) : '—'}</span>
					<span class="s">Prices set for {t.pricedModels} of {t.models} models · <a href="/settings#models">set prices</a></span>
				</div>
				<div class="card kpi">
					<span class="k"><Timer />Median time to first token</span><span class="v">{secs(t.medianTtft)}</span>
					<span class="s">Median total <b>{secs(t.medianTotal, 1)}</b></span>
				</div>
				<div class="card kpi">
					<span class="k"><TriangleAlert />Errors &amp; retries</span><span class="v">{t.errors + t.cancelled}</span>
					<span class="s"><b>{t.retries}</b> retried · <b>{t.authFailures}</b> auth failures · <b>{t.cancelled}</b> stopped</span>
				</div>
			</div>

			<div class="two">
				<div class="card">
					<div class="card-head chart-head">
						<h3 class="grow">Tokens per day</h3>
						<div class="legend">
							<span><i style:background="var(--s1)"></i>Input</span><span><i style:background="var(--s2)"></i>Cached input</span><span><i style:background="var(--s3)"></i>Output</span>
						</div>
						<div class="seg sm" role="radiogroup" aria-label="Show as">
							<button class:on={view === 'chart'} role="radio" aria-checked={view === 'chart'} aria-label="Chart" data-tip="Chart" onclick={() => (view = 'chart')}><span class="icon-sm"><ChartColumn /></span></button>
							<button class:on={view === 'table'} role="radio" aria-checked={view === 'table'} aria-label="Table" data-tip="Table" onclick={() => (view = 'table')}><span class="icon-sm"><Table2 /></span></button>
						</div>
					</div>
					{#if view === 'chart'}
						<UsageChart {days} />
					{:else}
						<div class="scroll day-table">
							<table class="table" data-testid="day-table">
								<thead><tr><th>Day</th><th class="num">Requests</th><th class="num">Input</th><th class="num">Cached</th><th class="num">Output</th></tr></thead>
								<tbody>
									{#each [...days].reverse() as d (d.at)}
										<tr>
											<td>{new Date(d.at).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })}</td>
											<td class="num">{d.requests}</td><td class="num">{d.input.toLocaleString()}</td><td class="num">{d.cached.toLocaleString()}</td><td class="num">{d.output.toLocaleString()}</td>
										</tr>
									{/each}
								</tbody>
							</table>
						</div>
					{/if}
				</div>
				<div class="col side">
					<div class="card">
						<div class="card-head"><h3 class="grow">Tokens by role</h3><a class="xs" href="/settings#roles">Roles →</a></div>
						<div class="barlist">
							{#each byRole as g (g.key)}
								<div class="bl-row">
									<div class="row">{@render roleChip(g.key)}<span class="spacer"></span><span class="num">{short(g.tokens)}</span><span class="subtle num pct">{Math.round((g.tokens / roleSum) * 100)}%</span></div>
									<div class="track"><div class="fill" style:width="{(g.tokens / roleMax) * 100}%"></div></div>
								</div>
							{:else}
								<span class="small muted">No requests match these filters.</span>
							{/each}
						</div>
					</div>
					<div class="card card-pad col budget" data-testid="budget">
						<div class="row"><b class="grow">Soft limit</b><button class="btn ghost sm" onclick={editBudget}><Pencil />{budget ? 'Edit' : 'Set'}</button></div>
						{#if budget}
							<div class="row used">
								<span class="big num" data-testid="budget-used">{money(used)}</span>
								<span class="muted small">of {money(budget.limitUsd)} · last 30 days{budget.perProject && status?.projectName ? ` · ${status.projectName}` : ''}</span>
							</div>
							<div class="budget-bar" class:over={status?.over} class:warn={status?.warn && !status?.over}>
								<span style:width="{Math.min(100, (used / (budget.limitUsd || 1)) * 100)}%"></span>
								<span class="mark" style:left="{budget.warnPct}%" title="Warn at {budget.warnPct}%"></span>
							</div>
							<span class="xs subtle">
								{budget.perProject ? 'Each project has its own limit. ' : ''}You'll get a warning at {budget.warnPct}% ({money(((budget.limitUsd ?? 0) * budget.warnPct) / 100)}).
								Requests are never blocked. Models without prices don't count.
							</span>
						{:else}
							<span class="small muted">No limit set. A soft limit warns you when spending passes a share of it; it never blocks a request.</span>
						{/if}
					</div>
				</div>
			</div>

			<div class="card block">
				<div class="tabs" role="tablist">
					<button role="tab" aria-selected={tab === 'model'} class:on={tab === 'model'} onclick={() => (tab = 'model')}>By model</button>
					<button role="tab" aria-selected={tab === 'role'} class:on={tab === 'role'} onclick={() => (tab = 'role')}>By role</button>
					<button role="tab" aria-selected={tab === 'project'} class:on={tab === 'project'} onclick={() => (tab = 'project')}>By project</button>
					<button role="tab" aria-selected={tab === 'chat'} class:on={tab === 'chat'} onclick={() => (tab = 'chat')}>By chat</button>
				</div>
				<div class="scroll">
					{#if tab === 'model'}{@render breakdown('Model · provider', byModel, 'model')}
					{:else if tab === 'role'}{@render breakdown('Role', byRole, 'role')}
					{:else if tab === 'project'}{@render breakdown('Project', byProject, 'project')}
					{:else}{@render breakdown('Chat', byChat, 'chat')}{/if}
				</div>
				{#if tab === 'project'}<div class="xs subtle hint">Click a project to filter the whole page to it.</div>{/if}
			</div>

			{#if f.projectId}
				<div class="card block" data-testid="project-chats">
					<div class="card-head">
						<span class="icon-sm muted"><MessagesSquare /></span>
						<h3 class="grow">Chats in {projectName}</h3>
						<a class="btn sm" href="/studio/{f.projectId}"><ArrowUpRight />Open project</a>
					</div>
					<div class="list">
						{#each projectChats as g (g.key)}
							<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
							<div class="list-row hover" class:on={f.chatId === g.key} onclick={() => set('chatId', g.key || null)}>
								<span class="icon-sm subtle"><MessageSquare /></span>
								<span class="grow"><b class="small">{g.label}</b><span class="xs subtle line">{g.requests} requests · {g.compactions} compaction{g.compactions === 1 ? '' : 's'}</span></span>
								<span class="num small">{short(g.tokens)} tokens</span>
								<span class="num small muted cost">{g.priced ? money(g.cost) : '—'}</span>
								<span class="icon-sm subtle"><ChevronRight /></span>
							</div>
						{/each}
					</div>
				</div>
			{/if}

			<div class="card">
				<div class="card-head"><h3 class="grow">Request log</h3><span class="xs subtle">One row per model call. Click a row for details.</span></div>
				<div class="scroll">
					<table class="table log" data-testid="usage-log">
						<thead>
							<tr><th>Time</th><th>Project › chat</th><th>Role</th><th>Model</th><th class="num">In</th><th class="num">Out</th><th class="num">Cached</th><th class="num">TTFT</th><th class="num">Total</th><th>Status</th><th class="num">Cost</th></tr>
						</thead>
						<tbody>
							{#each shown as e (e.row.id)}
								{@const r = e.row}
								{@const st = statusText(r)}
								{@const sub = r.purpose === 'vision'}
								<tr data-usage-id={r.id} data-usage-status={r.status} class:sub onclick={() => (open = e)}>
									<td class="muted">{#if sub}<span class="icon-sm subtle sub-icon"><CornerDownRight /></span>{/if}{when(r.at)}</td>
									<td><span class="muted">{projectLabel(e)}</span> › {chatLabel(e)}</td>
									<td>
										{@render roleChip(roleKey(e))}
										{#if r.purpose === 'compaction'}<span class="badge xs">compaction</span>{:else if sub}<span class="badge xs">sub-step</span>{/if}
									</td>
									<td><span class="mono model">{r.model}</span><div class="xs subtle">{r.providerName}</div></td>
									<td class="num">{(r.promptTokens ?? 0).toLocaleString()}{#if r.estimated}<span class="est">est.</span>{/if}</td>
									<td class="num">{(r.completionTokens ?? 0).toLocaleString()}{#if r.estimated}<span class="est">est.</span>{/if}</td>
									<td class="num">{r.cachedTokens ? r.cachedTokens.toLocaleString() : '—'}</td>
									<td class="num">{secs(r.ttftMs)}</td>
									<td class="num">{secs(r.latencyMs, 1)}</td>
									<td><span class="badge {st.cls}">{st.text}</span></td>
									<td class="num">{money(r.costUsd ?? null)}</td>
								</tr>
							{:else}
								<tr><td colspan="11"><div class="empty"><div class="empty-icon"><SearchX /></div>No requests match these filters.</div></td></tr>
							{/each}
						</tbody>
					</table>
				</div>
				<div class="pager">
					<span class="small muted grow" data-testid="pager-info">
						{rows.length ? `${page * PER + 1}–${Math.min(rows.length, page * PER + PER)} of ${rows.length.toLocaleString()} requests` : '0 requests'}
					</span>
					<button class="btn sm" disabled={page === 0} onclick={() => page--}><ChevronLeft />Newer</button>
					<button class="btn sm" disabled={page + 1 >= pages} onclick={() => page++}>Older<ChevronRight /></button>
				</div>
			</div>
		{/if}
	</PageFrame>

	<!-- Request detail -->
	<aside class="drawer" class:open={!!open} aria-hidden={!open} aria-label="Request details" data-testid="usage-drawer">
		{#if open}
			{@const r = open.row}
			{@const input = (r.promptTokens ?? 0) - Math.min(r.cachedTokens ?? 0, r.promptTokens ?? 0)}
			{@const cached = Math.min(r.cachedTokens ?? 0, r.promptTokens ?? 0)}
			{@const out = r.completionTokens ?? 0}
			{@const tot = input + cached + out || 1}
			{@const st = statusText(r)}
			<div class="card-head">
				<div class="grow">
					<h3 class="row dtitle">{@render roleChip(roleKey(open))}<span class="muted">· {when(r.at)}</span></h3>
					<div class="xs subtle mono">#{r.id}{r.runId ? ` · run ${r.runId}` : ''}</div>
				</div>
				<button class="btn ghost icon sm" aria-label="Close" onclick={() => (open = null)}><X /></button>
			</div>
			<div class="drawer-body">
				{#if r.status === 'error'}
					<div class="callout danger small">
						<span class="ic danger-ic"><OctagonAlert /></span>
						<span>
							<b>{r.httpStatus ?? ''} {r.errorCode ?? 'Error'}.</b>
							{#if r.httpStatus === 401 || r.httpStatus === 403}The key for {r.providerName} was rejected. Nothing was billed. <a href="/settings#providers">Fix provider</a>{:else}The request failed{r.retries ? ` after ${r.retries} retr${r.retries > 1 ? 'ies' : 'y'}` : ''}.{/if}
						</span>
					</div>
				{:else if r.status === 'cancelled'}
					<div class="callout small"><span class="ic muted"><CircleStop /></span><span>You stopped this run. Tokens up to the cancel are counted.</span></div>
				{:else if r.retries}
					<div class="callout warning small"><span class="ic warn-ic"><Clock /></span><span><b>Retried ×{r.retries}</b> after rate limits or dropped connections, then succeeded. Tokens are from the successful attempt.</span></div>
				{/if}
				<dl class="dl">
					<dt>Project</dt><dd>{projectLabel(open)}</dd>
					<dt>Chat</dt><dd>{chatLabel(open)}</dd>
					<dt>Purpose</dt><dd>{purposeLabel(r.purpose)}</dd>
					<dt>Model</dt><dd class="mono">{r.model}</dd>
					<dt>Provider</dt><dd>{r.providerName}</dd>
					<dt>API</dt><dd>Chat Completions · streaming</dd>
				</dl>
				<div class="col dsec">
					<b class="small">Tokens {#if r.estimated}<span class="badge warning">estimated locally</span>{:else}<span class="badge success">provider-reported</span>{/if}</b>
					<div class="stack-mini">
						<span style:width="{(input / tot) * 100}%" style:background="var(--s1)"></span><span style:width="{(cached / tot) * 100}%" style:background="var(--s2)"></span><span style:width="{(out / tot) * 100}%" style:background="var(--s3)"></span>
					</div>
					<dl class="dl">
						<dt><i class="sw" style:background="var(--s1)"></i>Input</dt><dd class="num">{input.toLocaleString()}</dd>
						<dt><i class="sw" style:background="var(--s2)"></i>Cached input</dt><dd class="num">{cached.toLocaleString()}</dd>
						<dt><i class="sw" style:background="var(--s3)"></i>Output</dt><dd class="num">{out.toLocaleString()}</dd>
						{#if r.reasoningTokens}<dt>Reasoning</dt><dd class="num">{r.reasoningTokens.toLocaleString()} <span class="xs subtle">(in output)</span></dd>{/if}
						<dt>Cost</dt><dd>{#if r.costUsd == null}— <span class="xs subtle">· <a href="/settings#models">set a price</a> for this model</span>{:else}{money(r.costUsd)}{/if}</dd>
					</dl>
				</div>
				<div class="col dsec">
					<b class="small">Timing</b>
					<dl class="dl">
						<dt>Time to first token</dt><dd>{r.ttftMs ? `${r.ttftMs.toLocaleString()} ms` : '—'}</dd>
						<dt>Total</dt><dd>{r.latencyMs.toLocaleString()} ms</dd>
						<dt>Retries</dt><dd>{r.retries}</dd>
						<dt>Status</dt><dd><span class="badge {st.cls}">{st.text}</span></dd>
					</dl>
				</div>
				<div class="callout small"><span class="ic muted"><Lock /></span><span class="muted">Only numbers are logged. The prompt, reply and API key are not stored.</span></div>
			</div>
		{/if}
	</aside>
</div>

<Modal open={!!editing} title="Soft limit" width={440} busy={saving} onclose={() => (editing = null)}>
	{#if editing}
		<div class="col form">
			<label class="field">
				<span class="label">Limit</span>
				<div class="input-group"><span class="addon">$</span><input class="input" inputmode="decimal" aria-label="Limit in dollars" bind:value={editing.limit} /><span class="addon">per 30 days</span></div>
			</label>
			<label class="field">
				<span class="label">Scope</span>
				<select class="select" bind:value={editing.perProject}>
					<option value={false}>All projects</option>
					<option value={true}>Per project (each)</option>
				</select>
			</label>
			<label class="field">
				<span class="label">Warn at</span>
				<select class="select" bind:value={editing.warnPct}>
					{#each [50, 80, 90, 100] as p (p)}<option value={p}>{p}%</option>{/each}
				</select>
			</label>
			<div class="callout small"><span class="ic muted"><Info /></span><span class="muted">A soft limit only warns. Kiln never blocks or cancels a request because of it.</span></div>
		</div>
	{/if}
	{#snippet foot()}
		{#if budget}<button class="btn ghost danger-text" onclick={() => saveBudget(null)} disabled={saving}>Remove limit</button>{/if}
		<span class="spacer"></span>
		<button class="btn" onclick={() => (editing = null)} disabled={saving}>Cancel</button>
		<button class="btn primary" onclick={submitBudget} disabled={saving}>Save</button>
	{/snippet}
</Modal>

<style>
	/* Chart palette: categorical slots, light and dark steps. */
	.viz {
		display: contents;
		--s1: #2a78d6;
		--s2: #eb6834;
		--s3: #1baf7a;
		--s4: #eda100;
		--s5: #e87ba4;
		--bar: #2a78d6;
	}
	:global(:root[data-theme='dark']) .viz {
		--s1: #3987e5;
		--s2: #d95926;
		--s3: #199e70;
		--s4: #c98500;
		--s5: #d55181;
		--bar: #3987e5;
	}
	@media (prefers-color-scheme: dark) {
		:global(:root:not([data-theme='light'])) .viz {
			--s1: #3987e5;
			--s2: #d95926;
			--s3: #199e70;
			--s4: #c98500;
			--s5: #d55181;
			--bar: #3987e5;
		}
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		margin-bottom: 18px;
	}
	.filters .select {
		width: auto;
		min-width: 150px;
		height: 30px;
	}
	.filters .select:disabled {
		opacity: 0.5;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(5, 1fr);
		gap: 12px;
		margin-bottom: 16px;
	}
	.kpi {
		padding: 14px 16px;
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
	}
	.kpi .k {
		font-size: 12px;
		color: var(--text-2);
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.kpi .k :global(svg) {
		width: 14px;
		height: 14px;
	}
	.kpi .v {
		font-size: 24px;
		font-weight: 640;
		letter-spacing: -0.02em;
		font-variant-numeric: tabular-nums;
	}
	.kpi .s {
		font-size: 11.5px;
		color: var(--text-3);
	}
	.kpi .s b {
		display: inline;
		font-size: inherit;
		margin: 0;
		color: var(--text-2);
		font-weight: 560;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 320px;
		gap: 16px;
		margin-bottom: 16px;
	}
	.side {
		gap: 16px;
	}
	.block {
		margin-bottom: 16px;
	}
	.chart-head {
		border-bottom: 0;
		padding-bottom: 4px;
		gap: 14px;
	}
	.legend {
		display: flex;
		gap: 14px;
		flex-wrap: wrap;
		font-size: 12px;
		color: var(--text-2);
	}
	.legend span {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	.legend i {
		width: 10px;
		height: 10px;
		border-radius: 3px;
		display: inline-block;
	}
	.day-table {
		max-height: 260px;
	}
	.barlist {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 14px 16px 16px;
	}
	.bl-row {
		display: flex;
		flex-direction: column;
		gap: 5px;
		font-size: 12.5px;
	}
	.track {
		height: 8px;
		border-radius: 4px;
		background: var(--surface-2);
		overflow: hidden;
	}
	.fill {
		height: 100%;
		border-radius: 4px;
		background: var(--bar);
	}
	.pct {
		width: 36px;
		text-align: right;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.table td.num,
	.table th.num {
		text-align: right;
	}
	.share {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 120px;
	}
	.share .track {
		flex: 1;
		height: 6px;
	}
	.role {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		white-space: nowrap;
	}
	.role i {
		width: 8px;
		height: 8px;
		border-radius: 2px;
		background: var(--rc);
		display: inline-block;
	}
	.est {
		font-size: 10px;
		color: var(--warning);
		font-weight: 600;
		margin-left: 3px;
	}
	.est.flat {
		margin: 0;
	}
	.model {
		font-size: 12px;
		font-weight: 600;
	}
	.clickable {
		cursor: pointer;
	}
	.clickable:hover {
		background: var(--surface-2);
	}
	.hint {
		padding: 8px 16px 12px;
	}
	.log td {
		font-size: 12px;
		white-space: nowrap;
	}
	.log tbody tr[data-usage-id] {
		cursor: pointer;
	}
	.log tbody tr[data-usage-id]:hover {
		background: var(--surface-2);
	}
	.log .model {
		font-size: 11.5px;
		font-weight: 500;
	}
	.log .sub td:first-child {
		padding-left: 26px;
	}
	.sub-icon {
		vertical-align: -3px;
		margin-right: 4px;
		display: inline-flex;
	}
	.log .badge.xs {
		margin-left: 4px;
	}
	.pager {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 10px 16px;
		border-top: 1px solid var(--border);
	}
	.budget {
		gap: 10px;
	}
	.used {
		align-items: baseline;
		gap: 6px;
	}
	.big {
		font-size: 20px;
		font-weight: 640;
	}
	.budget-bar {
		height: 10px;
		border-radius: 99px;
		background: var(--surface-2);
		position: relative;
	}
	.budget-bar span:first-child {
		display: block;
		height: 100%;
		border-radius: 99px;
		background: var(--bar);
	}
	.budget-bar.warn span:first-child {
		background: var(--warning);
	}
	.budget-bar.over span:first-child {
		background: var(--danger);
	}
	.budget-bar .mark {
		position: absolute;
		top: -3px;
		bottom: -3px;
		width: 2px;
		background: var(--warning);
	}
	.list-row.on {
		background: var(--accent-soft);
	}
	.line {
		display: block;
	}
	.cost {
		width: 70px;
		text-align: right;
	}
	.dtitle {
		gap: 6px;
		font-weight: 500;
	}
	.dl {
		display: grid;
		grid-template-columns: 130px 1fr;
		gap: 8px 12px;
		font-size: 12.5px;
		margin: 0;
	}
	.dl dt {
		color: var(--text-3);
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.dl dd {
		margin: 0;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.sw {
		width: 8px;
		height: 8px;
		border-radius: 2px;
		display: inline-block;
	}
	.drawer-body {
		flex: 1;
		overflow: auto;
		padding: 16px 18px;
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.dsec {
		gap: 8px;
	}
	.stack-mini {
		display: flex;
		height: 10px;
		border-radius: 5px;
		overflow: hidden;
		gap: 2px;
		background: var(--surface);
	}
	.stack-mini span {
		display: block;
		height: 100%;
	}
	.ic {
		display: inline-flex;
	}
	.ic :global(svg) {
		width: 16px;
		height: 16px;
	}
	.danger-ic {
		color: var(--danger);
	}
	.warn-ic {
		color: var(--warning);
	}
	.form {
		gap: 14px;
	}
	.danger-text {
		color: var(--danger);
	}
	@media (max-width: 1100px) {
		.kpis {
			grid-template-columns: repeat(3, 1fr);
		}
		.two {
			grid-template-columns: 1fr;
		}
	}
</style>
