<script lang="ts">
	import { ArrowLeft, ArrowUp, Square, Trash2 } from '@lucide/svelte';
	import { onMount, tick } from 'svelte';
	import {
		appSettings,
		cancelCall,
		chatSend,
		inApp,
		listModels,
		listProviders,
		type ChatMessage,
		type ModelRow,
		type ProviderRow,
		type UsageRow
	} from '#lib/ipc/llm.ts';
	import { ms, usageTokens, usd } from '#lib/settings/format.ts';

	/** Scratch chat (M2): talk to one model, watch streaming, usage and cancel. */
	interface Turn {
		role: 'user' | 'assistant';
		text: string;
		reasoning?: string;
		model?: string;
		status?: 'streaming' | 'ok' | 'error' | 'cancelled';
		error?: string;
		notice?: string;
		usage?: UsageRow;
	}

	let providers = $state<ProviderRow[]>([]);
	let models = $state<ModelRow[]>([]);
	let modelId = $state<string | null>(null);
	let turns = $state<Turn[]>([]);
	let input = $state('');
	let requestId = $state<string | null>(null);
	let log: HTMLDivElement | undefined = $state();
	let loadError = $state<string | null>(null);

	const model = $derived(models.find((m) => m.id === modelId) ?? null);
	const busy = $derived(requestId !== null);

	onMount(async () => {
		if (!inApp()) {
			loadError = 'The scratch chat needs the Kiln app.';
			return;
		}
		try {
			const [p, m, s] = await Promise.all([listProviders(), listModels(), appSettings()]);
			providers = p;
			models = m;
			modelId = s.defaultModelId ?? m[0]?.id ?? null;
		} catch (e) {
			loadError = (e as Error).message;
		}
	});

	async function scroll() {
		await tick();
		log?.scrollTo({ top: log.scrollHeight });
	}

	function history(): ChatMessage[] {
		return turns
			.filter((t) => t.status !== 'error' && t.text)
			.map((t) => ({ role: t.role, content: t.text }));
	}

	async function send() {
		const text = input.trim();
		if (!text || !modelId || busy) return;
		input = '';
		turns.push({ role: 'user', text });
		const messages = history();
		turns.push({ role: 'assistant', text: '', model: model?.name, status: 'streaming' });
		const reply = turns[turns.length - 1];
		const id = `chat:${crypto.randomUUID()}`;
		requestId = id;
		void scroll();
		try {
			const res = await chatSend(id, modelId, messages, (e) => {
				switch (e.type) {
					case 'textDelta':
						reply.text += e.text;
						reply.notice = undefined;
						void scroll();
						break;
					case 'reasoningDelta':
						reply.reasoning = (reply.reasoning ?? '') + e.text;
						break;
					case 'retrying':
						reply.notice = `Retrying (attempt ${e.attempt}) in ${(e.delayMs / 1000).toFixed(1)} s: ${e.reason}`;
						break;
				}
			});
			reply.usage = res.usage;
			if (res.error?.kind === 'cancelled') reply.status = 'cancelled';
			else if (res.error) {
				reply.status = 'error';
				reply.error = res.error.message;
			} else reply.status = 'ok';
		} catch (e) {
			reply.status = 'error';
			reply.error = (e as Error).message;
		} finally {
			requestId = null;
			reply.notice = undefined;
			void scroll();
		}
	}

	function stop() {
		if (requestId) void cancelCall(requestId);
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
			e.preventDefault();
			void send();
		}
	}
</script>

<main class="main">
	<div class="titlebar has-traffic" data-tauri-drag-region>
		<a class="btn ghost sm" href="/settings#models"><ArrowLeft />Settings</a>
		<h3>Scratch chat</h3>
		<span class="badge">dev · M2</span>
		<span class="spacer"></span>
		<select class="select" bind:value={modelId} disabled={busy} aria-label="Model" style="max-width:320px">
			{#each providers as p (p.id)}
				<optgroup label={p.name}>
					{#each models.filter((m) => m.providerId === p.id) as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
				</optgroup>
			{/each}
		</select>
		<button class="btn ghost icon sm" aria-label="Clear chat" title="Clear chat" onclick={() => (turns = [])} disabled={busy}><Trash2 /></button>
	</div>

	<div class="log" bind:this={log}>
		{#if loadError}
			<div class="callout warning small">{loadError}</div>
		{:else if !models.length}
			<div class="callout small">No models yet. Add and test a provider in <a href="/settings#providers">Settings → Providers</a>.</div>
		{:else if !turns.length}
			<p class="muted small empty-hint">Send a message to <span class="mono">{model?.name}</span>. Tip: include “[slow]” with a mock model to try Stop.</p>
		{/if}
		{#each turns as t, i (i)}
			<div class="turn {t.role}" data-status={t.status}>
				{#if t.reasoning}<details class="reasoning"><summary class="xs subtle">Thought</summary><p class="small muted">{t.reasoning}</p></details>{/if}
				<div class="bubble">{t.text}{#if t.status === 'streaming'}<span class="caret"></span>{/if}</div>
				{#if t.notice}<div class="xs" style="color:var(--warning)">{t.notice}</div>{/if}
				{#if t.status === 'error'}<div class="callout danger small">{t.error}</div>{/if}
				{#if t.role === 'assistant' && t.status && t.status !== 'streaming'}
					<div class="meta xs subtle mono">
						<span>{t.model}</span>
						{#if t.status === 'cancelled'}<span class="badge warning">Stopped</span>{/if}
						{#if t.usage}
							<span>{usageTokens(t.usage)}</span>
							<span>TTFT {ms(t.usage.ttftMs)}</span>
							<span>{ms(t.usage.latencyMs)}</span>
							{#if t.usage.retries}<span>{t.usage.retries} retr{t.usage.retries > 1 ? 'ies' : 'y'}</span>{/if}
							{#if t.usage.costUsd != null}<span>{usd(t.usage.costUsd)}</span>{/if}
						{/if}
					</div>
				{/if}
			</div>
		{/each}
	</div>

	<div class="composer-wrap">
		<div class="composer">
			<textarea
				class="textarea"
				rows="2"
				bind:value={input}
				onkeydown={onKey}
				placeholder={model ? `Message ${model.name}…` : 'Add a model first'}
				disabled={!model}
			></textarea>
			{#if busy}
				<button class="btn dark icon" aria-label="Stop" title="Stop" onclick={stop}><Square /></button>
			{:else}
				<button class="btn primary icon" aria-label="Send" onclick={send} disabled={!input.trim() || !model}><ArrowUp /></button>
			{/if}
		</div>
	</div>
</main>

<style>
	.titlebar {
		gap: 10px;
	}
	.log {
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding: 16px max(24px, calc((100% - 760px) / 2));
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.empty-hint {
		margin: auto;
	}
	.turn {
		display: flex;
		flex-direction: column;
		gap: 6px;
		max-width: 85%;
	}
	.turn.user {
		align-self: flex-end;
		align-items: flex-end;
	}
	.bubble {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		line-height: 1.55;
	}
	.user .bubble {
		background: var(--surface-2);
		padding: 8px 12px;
		border-radius: 12px;
	}
	.meta {
		display: flex;
		gap: 10px;
		flex-wrap: wrap;
		align-items: center;
	}
	.caret {
		display: inline-block;
		width: 7px;
		height: 1em;
		margin-left: 2px;
		vertical-align: text-bottom;
		background: var(--accent);
		animation: blink 1s steps(2) infinite;
	}
	@keyframes blink {
		50% {
			opacity: 0;
		}
	}
	.composer-wrap {
		padding: 12px max(24px, calc((100% - 760px) / 2)) 20px;
	}
	.composer {
		display: flex;
		gap: 8px;
		align-items: flex-end;
		padding: 8px;
		border: 1px solid var(--border-strong);
		border-radius: var(--r-lg);
		background: var(--surface);
	}
	.composer textarea {
		flex: 1;
		border: 0;
		box-shadow: none;
		resize: none;
		background: transparent;
	}
</style>
