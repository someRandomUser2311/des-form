<script lang="ts">
	import {
		ArrowLeft,
		ArrowRight,
		Check,
		Cloud,
		ImageOff,
		MessageCircleMore,
		MessageSquareText,
		MousePointerClick,
		OctagonAlert,
		RotateCw,
		Server,
		ShieldCheck,
		Sparkles
	} from '@lucide/svelte';
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';
	import {
		appSettings,
		cancelTest,
		inApp,
		listModels,
		setDefaultModel,
		setOnboarded,
		type Check as TestCheck,
		type ModelRow
	} from '#lib/ipc/llm.ts';
	import CheckList from '#lib/settings/CheckList.svelte';
	import ProviderForm from '#lib/settings/ProviderForm.svelte';
	import { saveAndTest } from '#lib/settings/connect.ts';
	import { defaultName, emptyDraft, validate, type ProviderDraft } from '#lib/settings/draft.ts';
	import { tokens, tools, vision } from '#lib/settings/format.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	const STEPS = ['Welcome', 'Connect a model', 'Test connection', 'Defaults'];

	let step = $state(1);
	let draft = $state<ProviderDraft>(emptyDraft());
	let onDisk = $state(true);
	let formError = $state<string | null>(null);

	let checks = $state<TestCheck[]>([]);
	let testing = $state(false);
	let testOk = $state(false);
	let testError = $state<string | null>(null);
	let tested = $state<ModelRow | null>(null);

	let models = $state<ModelRow[]>([]);
	let chosen = $state<string | null>(null);
	const chosenModel = $derived(models.find((m) => m.id === chosen) ?? null);
	const authFailed = $derived(checks.some((c) => c.kind === 'auth' && c.ok === false));
	const noVision = $derived(testOk && checks.some((c) => c.kind === 'vision' && c.ok === false));

	onMount(() => {
		if (inApp()) appSettings().then((s) => (onDisk = s.secretsFile != null));
	});

	async function runTest() {
		checks = [];
		testOk = false;
		testError = null;
		tested = null;
		testing = true;
		try {
			const out = await saveAndTest(draft, (c) => (checks = [...checks, c]));
			checks = out.checks;
			tested = out.model;
			// Streaming must work; missing tools or vision is a warning, not a blocker.
			testOk = out.checks.some((c) => c.kind === 'stream' && c.ok === true);
			if (!out.model && !authFailed) testError = 'Connected, but Kiln couldn’t find a chat model to test. Go back and enter a model name.';
			else if (!testOk && !authFailed) testError = out.provider.lastTest?.error ?? 'The test failed.';
		} catch (e) {
			testError = (e as Error).message;
		} finally {
			testing = false;
		}
	}

	async function loadModels() {
		if (!draft.id) return;
		const all = await listModels(draft.id);
		// Tested and named models first, then the rest of the list.
		models = [...all].sort((a, b) => Number(b.lastTestedAt != null) - Number(a.lastTestedAt != null) || Number(a.source === 'discovered') - Number(b.source === 'discovered'));
		chosen ??= tested?.id ?? models[0]?.id ?? null;
	}

	async function next() {
		if (step === 2) {
			formError = validate(draft);
			if (formError) return;
			if (!inApp()) {
				formError = 'Connecting a provider needs the Kiln app.';
				return;
			}
			step = 3;
			void runTest();
			return;
		}
		if (step === 3) {
			step = 4;
			await loadModels();
			return;
		}
		if (step === 4) {
			try {
				if (chosen) await setDefaultModel(chosen);
				await setOnboarded(true);
				toasts.show('You’re set. Kiln will use this model by default.', 'success');
				await goto('/');
			} catch (e) {
				toasts.show((e as Error).message, 'error');
			}
			return;
		}
		step++;
	}

	function back() {
		if (testing && draft.id) void cancelTest(draft.id);
		step = Math.max(1, step - 1);
	}

	async function skip() {
		if (inApp()) await setOnboarded(true).catch(() => {});
		await goto('/');
	}

	const nextLabel = $derived(['Get started', 'Test connection', 'Continue', 'Start designing'][step - 1]);
	const nextDisabled = $derived((step === 3 && (testing || !testOk)) || (step === 4 && !chosen));
</script>

<main class="main">
	<div class="titlebar has-traffic" data-tauri-drag-region>
		<span class="spacer"></span>
		<button class="btn ghost sm" onclick={skip} data-tip="Explore first; add a provider later in Settings → Providers">Skip for now</button>
	</div>

	<div class="ob-wrap">
		<div class="ob">
			<div class="stepper">
				{#each STEPS as label, i (label)}
					{#if i > 0}<div class="step-line"></div>{/if}
					<div class="step" class:on={step === i + 1} class:done={step > i + 1}>
						<span class="num">{#if step > i + 1}<Check class="icon-sm" />{:else}{i + 1}{/if}</span><span class="lbl">{label}</span>
					</div>
				{/each}
			</div>

			{#if step === 1}
				<section class="card ob-card">
					<div class="row" style="gap:10px"><div class="brand-mark" style="width:30px;height:30px;font-size:15px;border-radius:8px">K</div></div>
					<div class="col" style="gap:10px">
						<h1 class="ob-title">Design with your own models.</h1>
						<p class="ob-sub">Write a brief, pick a design system, and Kiln's agent builds a real HTML design. Then refine it down to a single element.</p>
					</div>
					<div class="col" style="gap:14px">
						<div class="feature"><div class="ficon"><MessageSquareText /></div><div><h4>Brief → design</h4><p class="muted small">Prototypes, landing pages, dashboards and slide decks as plain HTML, CSS and JS files you own.</p></div></div>
						<div class="feature"><div class="ficon"><MousePointerClick /></div><div><h4>Edit any element directly</h4><p class="muted small">Click to select, change text and styles in place. Only that element's source changes.</p></div></div>
						<div class="feature"><div class="ficon" style="color:var(--comment)"><MessageCircleMore /></div><div><h4>Comment on elements, send to the agent</h4><p class="muted small">Pin notes to exact elements and send one, some, or all to the agent with full context.</p></div></div>
					</div>
					<div class="callout">
						<ShieldCheck style="color:var(--success)" />
						<div class="small"><b>Local-first.</b> <span class="muted">Projects stay on this Mac. Kiln has no account and sends no telemetry. The only network calls are to model endpoints you configure.</span></div>
					</div>
				</section>
			{:else if step === 2}
				<section class="card ob-card">
					<div class="col" style="gap:6px">
						<h2>Connect a model provider</h2>
						<p class="muted">Bring your own key. You can add more providers later in Settings.</p>
					</div>
					<div class="ptype">
						<button class="ptype-card" class:on={draft.kind === 'openai'} onclick={() => (draft.kind = 'openai')}>
							<span class="radio"></span><span class="ptype-logo"><Server /></span>
							<h4>OpenAI-compatible</h4>
							<span class="muted small">LiteLLM, vLLM, Ollama, LM Studio or any <span class="mono xs">/chat/completions</span> endpoint.</span>
						</button>
						<button class="ptype-card" class:on={draft.kind === 'azure'} onclick={() => (draft.kind = 'azure')}>
							<span class="radio"></span><span class="ptype-logo"><Cloud /></span>
							<h4>Azure OpenAI</h4>
							<span class="muted small">Your Azure OpenAI resource and deployments, with API-key auth.</span>
						</button>
					</div>
					<ProviderForm bind:draft {onDisk} />
					{#if formError}<div class="callout danger small" role="alert"><OctagonAlert style="color:var(--danger)" />{formError}</div>{/if}
				</section>
			{:else if step === 3}
				<section class="card ob-card">
					<div class="row">
						<div class="col grow" style="gap:6px">
							<h2>Test connection</h2>
							<p class="muted">{defaultName(draft)} · <span class="mono small">{draft.baseUrl}</span></p>
						</div>
						<button class="btn sm" onclick={runTest} disabled={testing} data-tip="Check the key, streaming, tool calls and image input again"><RotateCw />Run again</button>
					</div>
					<CheckList {checks} running={testing} model={tested?.name} />
					{#if authFailed}
						<div class="callout danger">
							<OctagonAlert style="color:var(--danger)" />
							<div class="col" style="gap:4px">
								<b>The endpoint rejected the connection.</b>
								<span class="small muted">
									Check that the key belongs to this endpoint and hasn't been revoked. For LiteLLM, use a virtual key or the master key. For
									Azure, copy Key 1 or Key 2 from the resource's <i>Keys and Endpoint</i> page.
								</span>
								<div class="row" style="margin-top:6px"><button class="btn sm" onclick={() => (step = 2)}>Edit connection</button></div>
							</div>
						</div>
					{:else if testError}
						<div class="callout danger small" role="alert"><OctagonAlert style="color:var(--danger)" />{testError}</div>
					{/if}
					{#if noVision}
						<div class="callout warning">
							<ImageOff style="color:var(--warning)" />
							<div class="small">
								<b>Image input not supported by this model.</b>
								<span class="muted">Everything works, but screenshots won't be attached to comments you send to the agent. You can pick a vision model later.</span>
							</div>
						</div>
					{/if}
				</section>
			{:else}
				<section class="card ob-card">
					<div class="col" style="gap:6px">
						<h2>Choose your default model</h2>
						<p class="muted">{models.length} model{models.length === 1 ? '' : 's'} on <b>{defaultName(draft)}</b>. You can change this in Settings → Models.</p>
					</div>
					<div class="col model-list" style="gap:8px">
						{#each models as m (m.id)}
							<label class="model-opt" class:on={chosen === m.id}>
								<input type="radio" name="default-model" value={m.id} bind:group={chosen} />
								<div class="grow">
									<div class="mono small" style="font-weight:600">{m.name}</div>
									<div class="xs subtle">
										{#if m.lastTestedAt != null}Tested · tools {tools(m) ? 'yes' : 'no'} · vision {vision(m) ? 'yes' : 'no'}{:else}Not tested yet{/if}
										{#if m.contextWindow} · {tokens(m.contextWindow)} context{/if}
									</div>
								</div>
								{#if m.id === tested?.id}<span class="badge success">Tested</span>{/if}
							</label>
						{/each}
					</div>
					{#if chosenModel && chosenModel.lastTestedAt == null}
						<p class="xs subtle">This model hasn't been tested. You can test it later from Settings → Providers.</p>
					{/if}
				</section>
			{/if}

			<div class="ob-foot">
				<button class="btn ghost" onclick={back} style:visibility={step === 1 ? 'hidden' : 'visible'}><ArrowLeft />Back</button>
				<span class="spacer"></span>
				<span class="subtle small">Step {step} of 4</span>
				<button class="btn primary" onclick={next} disabled={nextDisabled}>
					{nextLabel}{#if step === 4}<Sparkles />{:else}<ArrowRight />{/if}
				</button>
			</div>
		</div>
	</div>
</main>

<style>
	.ob-wrap {
		flex: 1;
		overflow: auto;
		display: flex;
		justify-content: center;
		padding: 12px 24px 64px;
	}
	.ob {
		width: min(640px, 100%);
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.stepper {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 0 4px;
	}
	.step {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--text-3);
		font-weight: 540;
		font-size: 12.5px;
		white-space: nowrap;
	}
	.step .num {
		width: 22px;
		height: 22px;
		border-radius: 50%;
		display: grid;
		place-items: center;
		border: 1px solid var(--border-strong);
		background: var(--surface);
		font-size: 11px;
		font-weight: 650;
	}
	.step.on {
		color: var(--text);
	}
	.step.on .num {
		background: var(--text);
		color: var(--surface);
		border-color: var(--text);
	}
	.step.done {
		color: var(--text-2);
	}
	.step.done .num {
		background: var(--success-soft);
		color: var(--success);
		border-color: transparent;
	}
	.step-line {
		flex: 1;
		height: 1px;
		background: var(--border);
		min-width: 16px;
	}
	.ob-card {
		padding: 28px 32px;
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.ob-title {
		font-family: var(--font-display);
		font-weight: 400;
		font-size: 34px;
		letter-spacing: -0.01em;
		line-height: 1.1;
	}
	.ob-sub {
		font-size: 14px;
		color: var(--text-2);
		max-width: 52ch;
	}
	.feature {
		display: flex;
		gap: 12px;
		align-items: flex-start;
	}
	.ficon {
		width: 32px;
		height: 32px;
		border-radius: 9px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
		color: var(--text);
		flex: none;
	}
	.ptype {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 12px;
	}
	.ptype-card {
		text-align: left;
		padding: 14px;
		border-radius: var(--r-lg);
		border: 1px solid var(--border-strong);
		background: var(--surface);
		cursor: pointer;
		display: flex;
		flex-direction: column;
		gap: 6px;
		position: relative;
		font: inherit;
		color: inherit;
	}
	.ptype-card:hover {
		border-color: var(--text-3);
	}
	.ptype-card.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.ptype-card .radio {
		position: absolute;
		top: 14px;
		right: 14px;
		width: 16px;
		height: 16px;
		border-radius: 50%;
		border: 1.5px solid var(--border-strong);
	}
	.ptype-card.on .radio {
		border: 5px solid var(--accent);
	}
	.ptype-logo {
		width: 34px;
		height: 34px;
		border-radius: 9px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
	}
	.ob-foot {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.model-list {
		max-height: 360px;
		overflow: auto;
	}
	.model-opt {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 12px 14px;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		cursor: pointer;
	}
	.model-opt:hover {
		background: var(--surface-2);
	}
	.model-opt.on {
		border-color: var(--accent);
		background: var(--accent-soft);
	}
	.model-opt input {
		accent-color: var(--accent);
		margin: 0;
	}
	@media (max-width: 620px) {
		.ptype {
			grid-template-columns: 1fr;
		}
		.ob-card {
			padding: 22px 18px;
		}
		.step .lbl {
			display: none;
		}
	}
</style>
