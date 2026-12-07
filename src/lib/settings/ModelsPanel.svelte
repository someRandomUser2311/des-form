<script lang="ts">
	import { Activity, ArrowLeftRight, Cpu, Image, Info, OctagonAlert, Plus, RefreshCw, SlidersHorizontal, Star, Wrench } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import {
		addModel,
		appSettings,
		deleteModel,
		inApp,
		listModels,
		listProviders,
		refreshModels,
		setDefaultModel,
		updateModel,
		type ModelRow,
		type ProviderRow,
		type TokenParam
	} from '#lib/ipc/llm.ts';
	import { api, apiLabel, guessApi, tokens, tools, vision, type WireApi } from './format.ts';

	let providers = $state<ProviderRow[]>([]);
	let models = $state<ModelRow[]>([]);
	let defaultId = $state<string | null>(null);
	let filter = $state<'all' | 'tools' | 'vision'>('all');
	let loadError = $state<string | null>(null);
	let refreshing = $state(false);

	const providerName = (id: string) => providers.find((p) => p.id === id)?.name ?? '—';
	const failing = (id: string) => providers.find((p) => p.id === id)?.lastTest?.ok === false;
	const rows = $derived(models.filter((m) => filter === 'all' || (filter === 'tools' ? tools(m) : vision(m))));

	export async function load() {
		if (!inApp()) {
			loadError = 'Models are managed in the Kiln app.';
			return;
		}
		try {
			const [p, m, s] = await Promise.all([listProviders(), listModels(), appSettings()]);
			providers = p;
			models = m;
			defaultId = s.defaultModelId;
			loadError = null;
		} catch (e) {
			loadError = (e as Error).message;
		}
	}

	onMount(load);

	async function refresh() {
		refreshing = true;
		const failed: string[] = [];
		const before = models.length;
		for (const p of providers) {
			if (p.kind === 'azure' && !p.azureV1Route) continue;
			try {
				await refreshModels(p.id);
			} catch (e) {
				failed.push(`${p.name}: ${(e as Error).message}`);
			}
		}
		await load();
		const added = models.length - before;
		refreshing = false;
		if (failed.length) toasts.show(failed.join(' · '), 'error');
		else toasts.show(added ? `Found ${added} new model${added > 1 ? 's' : ''}` : 'No new models', 'success');
	}

	async function makeDefault(m: ModelRow) {
		try {
			await setDefaultModel(m.id);
			defaultId = m.id;
			toasts.show(`Default model: ${m.name}`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	// Edit modal.
	interface EditState {
		m: ModelRow;
		tools: 'auto' | 'on' | 'off';
		vision: 'auto' | 'on' | 'off';
		ctx: string;
		out: string;
		tokenParam: TokenParam;
		api: 'auto' | WireApi;
		pin: string;
		pout: string;
		pcache: string;
		error: string | null;
	}
	let edit = $state<EditState | null>(null);
	const tri = (v: boolean | null): 'auto' | 'on' | 'off' => (v == null ? 'auto' : v ? 'on' : 'off');
	const untri = (v: 'auto' | 'on' | 'off') => (v === 'auto' ? null : v === 'on');
	const str = (n: number | null) => (n == null ? '' : String(n));

	function openEdit(m: ModelRow) {
		edit = {
			m,
			tools: tri(m.toolsOverride),
			vision: tri(m.visionOverride),
			ctx: str(m.contextWindow),
			out: str(m.maxOutput),
			tokenParam: m.tokenParam,
			api: m.apiOverride ?? 'auto',
			pin: str(m.priceIn),
			pout: str(m.priceOut),
			pcache: str(m.priceCached),
			error: null
		};
	}

	function int(s: string, what: string): number | null {
		const t = s.trim().replace(/[,_\s]/g, '');
		if (!t) return null;
		const k = /^(\d+(?:\.\d+)?)([kKmM])$/.exec(t);
		const n = k ? Number(k[1]) * (k[2].toLowerCase() === 'k' ? 1000 : 1_000_000) : Number(t);
		if (!Number.isFinite(n) || n <= 0 || n > 100_000_000) throw new Error(`${what} must be a positive number of tokens.`);
		return Math.round(n);
	}
	function price(s: string): number | null {
		const t = s.trim().replace(/^\$/, '');
		if (!t) return null;
		const n = Number(t);
		if (!Number.isFinite(n) || n < 0) throw new Error('Prices must be zero or more.');
		return n;
	}

	async function saveEdit() {
		const e = edit;
		if (!e) return;
		try {
			const m = await updateModel(e.m.id, {
				toolsOverride: untri(e.tools),
				visionOverride: untri(e.vision),
				contextWindow: int(e.ctx, 'Context window'),
				maxOutput: int(e.out, 'Max output'),
				tokenParam: e.tokenParam,
				apiOverride: e.api === 'auto' ? null : e.api,
				priceIn: price(e.pin),
				priceOut: price(e.pout),
				priceCached: price(e.pcache)
			});
			models = models.map((x) => (x.id === m.id ? m : x));
			edit = null;
			toasts.show(`${m.name} saved`, 'success');
		} catch (err) {
			e.error = (err as Error).message;
		}
	}

	async function removeEdit() {
		const e = edit;
		if (!e) return;
		try {
			await deleteModel(e.m.id);
			edit = null;
			await load();
			toasts.show(`${e.m.name} removed`, 'success');
		} catch (err) {
			e.error = (err as Error).message;
		}
	}

	// Add modal.
	let adding = $state<{ providerId: string; name: string; error: string | null } | null>(null);
	async function saveAdd() {
		const a = adding;
		if (!a) return;
		try {
			const m = await addModel(a.providerId, a.name);
			adding = null;
			await load();
			toasts.show(`Added ${m.name}. Test the provider to detect its capabilities.`, 'success');
		} catch (err) {
			a.error = (err as Error).message;
		}
	}
</script>

<div class="sec-head">
	<div class="grow">
		<h2>Models</h2>
		<p class="muted">Models from your providers. Capabilities are detected by the connection test; override them if detection is wrong.</p>
	</div>
	<button class="btn" onclick={() => providers.length && (adding = { providerId: providers[0].id, name: '', error: null })} disabled={!providers.length} data-tip="Add a model or Azure deployment by name">
		<Plus />Add model
	</button>
	<button class="btn" onclick={refresh} disabled={refreshing || !providers.length} data-tip="Fetch each provider's model list again"><RefreshCw />{refreshing ? 'Refreshing…' : 'Refresh'}</button>
</div>

{#if loadError}
	<div class="callout warning"><OctagonAlert /><span class="small">{loadError}</span></div>
{:else if !models.length}
	<div class="card">
		<EmptyState icon={Cpu} title="No models yet">
			Add a provider and test it. Models it lists (or the Azure deployments you name) appear here.
		</EmptyState>
	</div>
{:else}
	<div class="card" style="overflow:hidden">
		<div class="card-head">
			<h3 class="grow">All models</h3>
			<div class="seg sm">
				<button class:on={filter === 'all'} data-tip="Every model" onclick={() => (filter = 'all')}>All</button>
				<button class:on={filter === 'tools'} data-tip="Models that can call tools (needed to edit files)" onclick={() => (filter = 'tools')}>Tool calling</button>
				<button class:on={filter === 'vision'} data-tip="Models that can read images" onclick={() => (filter = 'vision')}>Vision</button>
			</div>
		</div>
		<div class="scroll">
			<table class="table">
				<thead>
					<tr>
						<th>Model / deployment</th>
						<th>Provider</th>
						<th>Capabilities</th>
						<th>Context</th>
						<th>Max output</th>
						<th>Price / 1M tokens<div class="xs" style="font-weight:500">in · out · cached in</div></th>
						<th>Default</th>
						<th></th>
					</tr>
				</thead>
				<tbody>
					{#each rows as m (m.id)}
						{@const t = tools(m)}
						{@const v = vision(m)}
						<tr data-model={m.name}>
							<td>
								<div class="mono" style="font-weight:600;font-size:12.5px">{m.name}</div>
								{#if m.toolsOverride != null || m.visionOverride != null}<div class="xs" style="color:var(--warning)">Manually overridden</div>{/if}
								{#if m.lastTestedAt == null}<div class="xs subtle">Not tested</div>{:else if t === false}<div class="xs subtle">Artifact fallback mode</div>{/if}
							</td>
							<td class="small">
								{#if failing(m.providerId)}<span class="row" style="gap:6px"><span class="dot danger"></span>{providerName(m.providerId)}</span>{:else}{providerName(m.providerId)}{/if}
							</td>
							<td>
								<div class="caps">
									<span class="badge" class:success={t === true} class:cap-off={t === false}><Wrench class="icon-sm" />Tools</span>
									<span class="badge" class:success={v === true} class:cap-off={v === false}><Image class="icon-sm" />Vision</span>
									<span class="badge" class:success={m.streamUsage === true} class:warning={m.streamUsage === false} title={m.streamUsage === false ? 'No usage reported while streaming: token counts are estimated' : ''}>
										<Activity class="icon-sm" />{m.streamUsage === false ? 'Usage est.' : 'Usage'}
									</span>
									<span class="badge" class:accent={api(m) === 'responses'} data-api={api(m)} title={`Called through ${apiLabel(api(m))}${m.apiOverride ? ' (set by you)' : m.apiDetected ? ' (found by a call)' : ' (guessed from the name)'}`}>
										<ArrowLeftRight class="icon-sm" />{api(m) === 'responses' ? 'Responses' : 'Chat'}
									</span>
								</div>
							</td>
							<td class="small">{tokens(m.contextWindow)}</td>
							<td class="small">{tokens(m.maxOutput)}</td>
							<td class="small mono" style="white-space:nowrap">
								{#if m.priceIn != null && m.priceOut != null}${m.priceIn} · ${m.priceOut} · {m.priceCached != null ? `$${m.priceCached}` : '—'}{:else}<span class="subtle">— not set</span>{/if}
							</td>
							<td>
								<button class="btn ghost icon sm" class:active={defaultId === m.id} aria-label="Make default" data-tip={defaultId === m.id ? 'The default model: used when a role has none' : 'Make this the default model'} onclick={() => makeDefault(m)}>
									<Star />
								</button>
							</td>
							<td><button class="btn ghost sm" onclick={() => openEdit(m)} data-tip="Capabilities, context window, output limit and prices"><SlidersHorizontal class="icon-sm" />Edit</button></td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>
	<p class="xs subtle">
		Models without tool calling run in <b>artifact fallback mode</b>: they rewrite whole files instead of making precise edits. Models without
		vision don't get screenshots with element comments. “Usage est.” means the provider doesn't report tokens while streaming, so Kiln
		estimates them.
	</p>
{/if}

<Modal open={edit !== null} title="Edit model" subtitle={edit ? `${providerName(edit.m.providerId)} · ${edit.m.name}` : ''} width={500} onclose={() => (edit = null)}>
	{#if edit}
		<div class="callout info small"><Info style="color:var(--accent)" />Detected values come from the last connection test. Overrides win until you set them back to Auto.</div>
		<div class="card">
			<div class="set-row">
				<div class="lbl"><b>Tool calling</b><span>Detected: {edit.m.toolsDetected == null ? 'not tested' : edit.m.toolsDetected ? 'yes' : 'no'}</span></div>
				<div class="ctl seg sm">
					{#each ['auto', 'on', 'off'] as const as v (v)}<button class:on={edit.tools === v} onclick={() => edit && (edit.tools = v)}>{v === 'auto' ? 'Auto' : v === 'on' ? 'Yes' : 'No'}</button>{/each}
				</div>
			</div>
			<div class="set-row">
				<div class="lbl"><b>Image input (vision)</b><span>Detected: {edit.m.visionDetected == null ? 'not tested' : edit.m.visionDetected ? 'yes' : 'no'}</span></div>
				<div class="ctl seg sm">
					{#each ['auto', 'on', 'off'] as const as v (v)}<button class:on={edit.vision === v} onclick={() => edit && (edit.vision = v)}>{v === 'auto' ? 'Auto' : v === 'on' ? 'Yes' : 'No'}</button>{/each}
				</div>
			</div>
			<div class="set-row">
				<div class="lbl"><b>Context window</b><span>e.g. 128000 or 128k</span></div>
				<div class="ctl"><div class="input-group" style="width:160px"><input class="input" bind:value={edit.ctx} placeholder="unknown" /><span class="addon">tokens</span></div></div>
			</div>
			<div class="set-row">
				<div class="lbl"><b>Max output</b><span>Sent with each request when set</span></div>
				<div class="ctl"><div class="input-group" style="width:160px"><input class="input" bind:value={edit.out} placeholder="provider default" /><span class="addon">tokens</span></div></div>
			</div>
			<div class="set-row">
				<div class="lbl">
					<b>API</b>
					<span>
						{#if edit.api === 'auto'}
							Auto uses {apiLabel(edit.m.apiDetected ?? guessApi(edit.m.name))}{edit.m.apiDetected ? ' (a call found it works)' : ' (from the model name)'} and switches when the provider asks.
						{:else if edit.api === 'responses'}
							/responses: reasoning models can call tools while reasoning, and keep their reasoning between steps.
						{:else}
							/chat/completions: works with nearly every OpenAI-compatible server.
						{/if}
					</span>
				</div>
				<div class="ctl seg sm" role="radiogroup" aria-label="API">
					{#each [['auto', 'Auto'], ['chatCompletions', 'Chat Completions'], ['responses', 'Responses']] as const as [v, l] (v)}
						<button role="radio" aria-checked={edit.api === v} class:on={edit.api === v} onclick={() => edit && (edit.api = v)}>{l}</button>
					{/each}
				</div>
			</div>
			<div class="set-row">
				<div class="lbl"><b>Output limit parameter</b><span>Chat Completions only. o-series and GPT-5 models need max_completion_tokens</span></div>
				<div class="ctl">
					<select class="select mono" bind:value={edit.tokenParam}>
						<option value="max_tokens">max_tokens</option>
						<option value="max_completion_tokens">max_completion_tokens</option>
					</select>
				</div>
			</div>
		</div>
		<div class="card">
			<div class="card-head" style="padding:12px 16px"><b class="grow">Price per 1M tokens</b><span class="xs subtle">Optional · for cost estimates only</span></div>
			<div class="set-row"><div class="lbl"><b>Input</b></div><div class="ctl"><div class="input-group"><span class="addon">$</span><input class="input price-in" bind:value={edit.pin} placeholder="—" /></div></div></div>
			<div class="set-row"><div class="lbl"><b>Output</b></div><div class="ctl"><div class="input-group"><span class="addon">$</span><input class="input price-in" bind:value={edit.pout} placeholder="—" /></div></div></div>
			<div class="set-row">
				<div class="lbl"><b>Cached input</b><span>Leave empty if the provider doesn't discount cached tokens.</span></div>
				<div class="ctl"><div class="input-group"><span class="addon">$</span><input class="input price-in" bind:value={edit.pcache} placeholder="—" /></div></div>
			</div>
		</div>
		{#if edit.error}<div class="callout danger small" role="alert"><OctagonAlert style="color:var(--danger)" />{edit.error}</div>{/if}
	{/if}
	{#snippet foot()}
		<button class="btn ghost danger" style="margin-right:auto" onclick={removeEdit}>Remove model</button>
		<button class="btn" onclick={() => (edit = null)}>Cancel</button>
		<button class="btn primary" onclick={saveEdit}>Save</button>
	{/snippet}
</Modal>

<Modal open={adding !== null} title="Add model" width={460} onclose={() => (adding = null)}>
	{#if adding}
		<label class="field">
			<span class="label">Provider</span>
			<select class="select" bind:value={adding.providerId}>
				{#each providers as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
			</select>
		</label>
		<label class="field">
			<span class="label">{providers.find((p) => p.id === adding?.providerId)?.kind === 'azure' ? 'Deployment name' : 'Model id'}</span>
			<input class="input mono" bind:value={adding.name} placeholder="gpt-4o-mini" spellcheck="false" />
		</label>
		{#if adding.error}<div class="callout danger small" role="alert"><OctagonAlert style="color:var(--danger)" />{adding.error}</div>{/if}
	{/if}
	{#snippet foot()}
		<button class="btn" onclick={() => (adding = null)}>Cancel</button>
		<button class="btn primary" onclick={saveAdd} disabled={!adding?.name.trim()}>Add</button>
	{/snippet}
</Modal>

<style>
	.sec-head {
		display: flex;
		align-items: flex-end;
		gap: 8px;
	}
	.sec-head p {
		margin-top: 4px;
	}
	.caps {
		display: flex;
		gap: 4px;
		flex-wrap: wrap;
	}
	.cap-off {
		opacity: 0.55;
		text-decoration: line-through;
	}
	.price-in {
		width: 72px;
		text-align: right;
	}
	.set-row {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 12px 16px;
		border-bottom: 1px solid var(--border);
	}
	.set-row:last-child {
		border-bottom: 0;
	}
	.set-row .lbl {
		flex: 1;
		min-width: 0;
	}
	.set-row .lbl b {
		display: block;
		font-weight: 560;
	}
	.set-row .lbl span {
		font-size: 12px;
		color: var(--text-3);
	}
	.set-row .ctl {
		flex: none;
		display: flex;
		align-items: center;
		gap: 8px;
	}
</style>
