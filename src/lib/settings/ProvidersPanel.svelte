<script lang="ts">
	import {
		Activity,
		Boxes,
		Clock,
		Cloud,
		CloudOff,
		Cpu,
		Ellipsis,
		KeyRound,
		List,
		Lock,
		OctagonAlert,
		Pencil,
		Plug,
		Plus,
		Server,
		Trash2
	} from '@lucide/svelte';
	import { onMount } from 'svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import {
		appSettings,
		cancelTest,
		deleteProvider,
		inApp,
		listModels,
		listProviders,
		testProvider,
		type Check,
		type ModelRow,
		type ProviderRow
	} from '#lib/ipc/llm.ts';
	import CheckList from './CheckList.svelte';
	import ProviderForm from './ProviderForm.svelte';
	import { saveAndTest, saveDraft } from './connect.ts';
	import { draftFrom, emptyDraft, validate, type ProviderDraft } from './draft.ts';
	import { ago, kindLabel, ms, providerStatus } from './format.ts';

	let { onchange }: { onchange?: () => void } = $props();

	let providers = $state<ProviderRow[]>([]);
	let models = $state<ModelRow[]>([]);
	let defaultModelId = $state<string | null>(null);
	let keychain = $state(true);
	let loaded = $state(false);
	let loadError = $state<string | null>(null);

	// Add / edit modal.
	let draft = $state<ProviderDraft | null>(null);
	let formError = $state<string | null>(null);
	let checks = $state<Check[]>([]);
	let testing = $state(false);
	let testedModel = $state<string | null>(null);
	let saving = $state(false);

	// Card actions.
	let menuFor = $state<string | null>(null);
	let removing = $state<ProviderRow | null>(null);
	let cardTest = $state<Record<string, { running: boolean; checks: Check[] }>>({});

	const modelsOf = (id: string) => models.filter((m) => m.providerId === id);

	async function load() {
		if (!inApp()) {
			loadError = 'Providers are managed in the Kiln app.';
			loaded = true;
			return;
		}
		try {
			const [p, m, s] = await Promise.all([listProviders(), listModels(), appSettings()]);
			providers = p;
			models = m;
			defaultModelId = s.defaultModelId;
			keychain = s.keychain;
			loadError = null;
		} catch (e) {
			loadError = (e as Error).message;
		}
		loaded = true;
	}

	onMount(load);

	function openAdd() {
		draft = emptyDraft();
		resetTest();
	}

	function openEdit(p: ProviderRow) {
		menuFor = null;
		draft = draftFrom(p, p.kind === 'azure' ? modelsOf(p.id).map((m) => m.name) : []);
		resetTest();
	}

	function resetTest() {
		formError = null;
		checks = [];
		testedModel = null;
	}

	function check(): boolean {
		formError = draft ? validate(draft) : null;
		return !formError;
	}

	async function save() {
		if (!draft || !check()) return;
		saving = true;
		try {
			const p = await saveDraft(draft);
			toasts.show(p.keyHint ? `${p.name} saved · key stored in ${keychain ? 'Keychain' : 'memory'}` : `${p.name} saved`, 'success');
			draft = null;
			await load();
			onchange?.();
		} catch (e) {
			formError = (e as Error).message;
		} finally {
			saving = false;
		}
	}

	async function testInModal() {
		if (!draft || !check()) return;
		checks = [];
		testedModel = null;
		testing = true;
		try {
			const out = await saveAndTest(draft, (c) => (checks = [...checks, c]));
			checks = out.checks;
			testedModel = out.model?.name ?? null;
			if (!out.model && out.checks.every((c) => c.ok !== false)) {
				formError = 'Connected, but no chat model to test with. Enter a model name and test again.';
			}
			await load();
			onchange?.();
		} catch (e) {
			formError = (e as Error).message;
		} finally {
			testing = false;
		}
	}

	/** Model to test from a card: the default if it's here, else the last tested, else any. */
	function cardModel(p: ProviderRow): string | null {
		const ms = modelsOf(p.id);
		const pick =
			ms.find((m) => m.id === defaultModelId) ??
			[...ms].filter((m) => m.lastTestedAt).sort((a, b) => (b.lastTestedAt ?? 0) - (a.lastTestedAt ?? 0))[0] ??
			ms.find((m) => m.source !== 'discovered') ??
			null;
		return pick?.name ?? null;
	}

	async function testCard(p: ProviderRow) {
		menuFor = null;
		cardTest[p.id] = { running: true, checks: [] };
		try {
			const out = await testProvider(p.id, cardModel(p), (c) => cardTest[p.id].checks.push(c));
			cardTest[p.id] = { running: false, checks: out.checks };
			toasts.show(out.ok ? `${p.name}: all checks passed` : `${p.name}: ${out.provider.lastTest?.error ?? 'test failed'}`, out.ok ? 'success' : 'error');
			await load();
			onchange?.();
		} catch (e) {
			cardTest[p.id] = { running: false, checks: [] };
			toasts.show((e as Error).message, 'error');
		}
	}

	async function remove() {
		const p = removing;
		if (!p) return;
		removing = null;
		try {
			await deleteProvider(p.id);
			toasts.show(`${p.name} removed · key deleted from ${keychain ? 'Keychain' : 'memory'}`, 'success');
			await load();
			onchange?.();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	function closeModal() {
		if (testing && draft?.id) void cancelTest(draft.id);
		draft = null;
	}

	function modelSummary(p: ProviderRow): string {
		const ms = modelsOf(p.id);
		if (p.kind === 'azure' && !p.azureV1Route) {
			if (!ms.length) return 'No deployments';
			const names = ms.map((m) => m.name);
			return `${ms.length} deployment${ms.length > 1 ? 's' : ''}: ${names.slice(0, 4).join(', ')}${names.length > 4 ? '…' : ''}`;
		}
		return `${ms.length} model${ms.length === 1 ? '' : 's'}`;
	}

	function endpoint(p: ProviderRow): string {
		if (p.kind !== 'azure') return p.baseUrl;
		return p.azureV1Route ? `${p.baseUrl} · /openai/v1` : `${p.baseUrl} · api-version ${p.azureApiVersion ?? '2024-10-21'}`;
	}
</script>

<svelte:window onclick={(e) => menuFor && !(e.target as Element).closest('.menu-wrap') && (menuFor = null)} />

<div class="sec-head">
	<div class="grow">
		<h2>Providers</h2>
		<p class="muted">OpenAI-compatible endpoints (LiteLLM, vLLM, Ollama…) and Azure OpenAI. All calls use Chat Completions.</p>
	</div>
	<button class="btn primary" onclick={openAdd} disabled={!inApp()} data-tip="Connect a LiteLLM, OpenAI-compatible or Azure OpenAI endpoint"><Plus />Add provider</button>
</div>

{#if loadError}
	<div class="callout warning"><OctagonAlert /><span class="small">{loadError}</span></div>
{:else if loaded && providers.length === 0}
	<div class="card">
		<EmptyState icon={Plug} title="No providers yet">
			Add a LiteLLM / OpenAI-compatible endpoint or an Azure OpenAI resource to start designing.
			{#snippet actions()}<button class="btn primary" onclick={openAdd}><Plus />Add provider</button>{/snippet}
		</EmptyState>
	</div>
{/if}

<div class="col" style="gap:12px">
	{#each providers as p (p.id)}
		{@const status = providerStatus(p)}
		{@const t = cardTest[p.id]}
		<div class="card prov" class:err={status === 'error'} data-provider={p.name}>
			<div class="prov-top">
				<div class="prov-ic" class:bad={status === 'error'}>
					{#if status === 'error'}<CloudOff />{:else if p.kind === 'azure'}<Cloud />{:else}<Server />{/if}
				</div>
				<div class="grow" style="min-width:0">
					<div class="row">
						<h3>{p.name}</h3>
						<span class="badge">{kindLabel(p.kind)}</span>
						{#if t?.running}
							<span class="badge"><span class="spin"></span>Testing…</span>
						{:else if status === 'ok'}
							<span class="badge success"><span class="dot success"></span>Connected</span>
						{:else if status === 'error'}
							<span class="badge danger"><span class="dot danger"></span>{p.lastTest?.error?.startsWith('the provider rejected the key') ? 'Auth failed' : 'Test failed'}</span>
						{:else}
							<span class="badge">Not tested</span>
						{/if}
					</div>
					<div class="mono small muted truncate" style="margin-top:3px">{endpoint(p)}</div>
					<div class="xs subtle row" style="gap:5px;margin-top:6px">
						<KeyRound class="icon-sm" />
						{#if p.keyHint}Key stored in {keychain ? 'macOS Keychain' : 'memory (debug)'} · ••••{p.keyHint} ·
							<button class="link" onclick={() => openEdit(p)}>Replace</button>
						{:else}No API key{/if}
					</div>
					{#if status === 'error' && p.lastTest?.error && !t?.running}
						<div class="callout danger" style="margin-top:10px;padding:9px 12px">
							<OctagonAlert style="color:var(--danger)" />
							<div class="small">{p.lastTest.error}</div>
						</div>
					{/if}
				</div>
				<button class="btn sm" class:primary={status === 'error'} onclick={() => testCard(p)} disabled={t?.running} data-tip="Check the key, streaming, tool calls and image input">
					<Activity />Test
				</button>
				<div class="menu-wrap">
					<button class="btn ghost icon sm" aria-label="More" data-tip="Test, edit or remove" onclick={() => (menuFor = menuFor === p.id ? null : p.id)}><Ellipsis /></button>
					{#if menuFor === p.id}
						<div class="menu">
							<button onclick={() => testCard(p)}><Activity />Test connection</button>
							<button onclick={() => openEdit(p)}><Pencil />Edit</button>
							<div class="sep"></div>
							<button style="color:var(--danger)" onclick={() => ((menuFor = null), (removing = p))}><Trash2 />Remove</button>
						</div>
					{/if}
				</div>
			</div>
			<div class="prov-meta">
				<span>{#if p.kind === 'azure' && !p.azureV1Route}<Boxes class="icon-sm" />{:else}<Cpu class="icon-sm" />{/if}{modelSummary(p)}</span>
				{#if p.lastTest}
					<span><Clock class="icon-sm" />{p.lastTest.ok ? 'Tested' : 'Failed'} {ago(p.lastTest.at)}{p.lastTest.ok ? ` · ${ms(p.lastTest.ms)}` : ''}</span>
				{/if}
				{#if p.headers.length}<span><List class="icon-sm" />{p.headers.length} extra header{p.headers.length > 1 ? 's' : ''}</span>{/if}
				{#if p.allowPrivateNetwork}<span>Local network allowed</span>{/if}
			</div>
		</div>
	{/each}
</div>

<div class="callout">
	<Lock class="muted" />
	<div class="small muted">
		API keys live only in the macOS Keychain (Windows Credential Manager on Windows). They are never written to project files,
		the database, exports or logs, and are never sent back to the interface after saving.
	</div>
</div>

<Modal
	open={draft !== null}
	title={draft?.id ? 'Edit provider' : 'Add provider'}
	width={640}
	busy={saving}
	onclose={closeModal}
>
	{#if draft}
		{#if !draft.id}
			<div class="seg" style="align-self:flex-start">
				<button class:on={draft.kind === 'openai'} onclick={() => draft && (draft.kind = 'openai')} data-tip="LiteLLM, OpenAI, OpenRouter, Ollama and other /v1/chat/completions endpoints"><Server class="icon-sm" />OpenAI-compatible</button>
				<button class:on={draft.kind === 'azure'} onclick={() => draft && (draft.kind = 'azure')} data-tip="An Azure OpenAI resource with deployments and an api-key"><Cloud class="icon-sm" />Azure OpenAI</button>
			</div>
		{/if}
		<ProviderForm bind:draft {keychain} />
		<div class="card" style="background:var(--surface-2)">
			<div class="row" style="padding:10px 12px">
				<b class="grow small">Connection test</b>
				{#if testing}
					<button class="btn sm" onclick={() => draft?.id && cancelTest(draft.id)}>Stop</button>
				{:else}
					<button class="btn sm" onclick={testInModal}><Activity />{checks.length ? 'Test again' : 'Test connection'}</button>
				{/if}
			</div>
			<div style="padding:0 12px 12px">
				{#if checks.length || testing}
					<CheckList {checks} running={testing} model={testedModel} />
				{:else}
					<span class="xs subtle">Not tested yet. Testing saves the provider first. You can also save without testing.</span>
				{/if}
			</div>
		</div>
		{#if formError}<div class="callout danger small" role="alert"><OctagonAlert style="color:var(--danger)" />{formError}</div>{/if}
	{/if}
	{#snippet foot()}
		<button class="btn" onclick={closeModal} disabled={saving}>Cancel</button>
		<button class="btn primary" onclick={save} disabled={saving || testing}>{saving ? 'Saving…' : 'Save provider'}</button>
	{/snippet}
</Modal>

<Modal open={removing !== null} title="Remove provider?" width={440} onclose={() => (removing = null)}>
	<p class="muted">
		<b>{removing?.name}</b> and its {removing ? modelsOf(removing.id).length : 0} models are removed, and its key is deleted from the
		{keychain ? 'Keychain' : 'in-memory store'}. Usage history is kept.
	</p>
	{#snippet foot()}
		<button class="btn" onclick={() => (removing = null)}>Cancel</button>
		<button class="btn danger solid" onclick={remove}>Remove</button>
	{/snippet}
</Modal>

<style>
	.sec-head {
		display: flex;
		align-items: flex-end;
		gap: 12px;
	}
	.sec-head p {
		margin-top: 4px;
	}
	.prov {
		display: flex;
		flex-direction: column;
	}
	.prov-top {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		padding: 14px 16px;
	}
	.prov-ic {
		width: 36px;
		height: 36px;
		border-radius: 10px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
		flex: none;
	}
	.prov-ic.bad {
		color: var(--danger);
		background: var(--danger-soft);
	}
	.prov-meta {
		display: flex;
		gap: 18px;
		flex-wrap: wrap;
		padding: 10px 16px;
		border-top: 1px solid var(--border);
		background: var(--surface-2);
		border-radius: 0 0 var(--r-lg) var(--r-lg);
		font-size: 12px;
		color: var(--text-2);
	}
	.prov-meta span {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}
	.prov.err {
		border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
	}
	.menu-wrap {
		position: relative;
	}
	.menu-wrap .menu {
		position: absolute;
		right: 0;
		top: 30px;
		z-index: 30;
	}
	.link {
		border: 0;
		background: none;
		padding: 0;
		color: var(--accent);
		cursor: pointer;
		font: inherit;
	}
	.spin {
		width: 10px;
		height: 10px;
		border-radius: 50%;
		border: 2px solid var(--border-strong);
		border-top-color: var(--accent);
		animation: spin 0.7s linear infinite;
		display: inline-block;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
