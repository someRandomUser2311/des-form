<script lang="ts">
	import { Eye, EyeOff, KeyRound, Lock, LockOpen, Plus, X } from '@lucide/svelte';
	import { AZURE_API_VERSIONS, defaultName, modelList, syncPrivate, type ProviderDraft } from './draft.ts';

	interface Props {
		draft: ProviderDraft;
		/** Keys go to the encrypted key file (false in debug runs with in-memory secrets). */
		onDisk?: boolean;
	}

	let { draft = $bindable(), onDisk = true }: Props = $props();

	let reveal = $state(false);
	const store = $derived(onDisk ? 'Kiln’s encrypted key file' : 'memory only (debug build)');
	const azure = $derived(draft.kind === 'azure');
	const route = $derived.by(() => {
		const dep = modelList(draft)[0] ?? '{name}';
		return draft.azureV1Route
			? '/openai/v1/chat/completions'
			: `/openai/deployments/${dep}/chat/completions?api-version=${draft.azureApiVersion || AZURE_API_VERSIONS[0]}`;
	});

	function addHeader() {
		draft.headers.push({ name: '', value: '', secret: false, stored: false });
	}
</script>

<div class="form-grid">
	<label class="field">
		<span class="label">Display name</span>
		<input class="input" bind:value={draft.name} placeholder={defaultName({ ...draft, name: '' })} maxlength="80" />
	</label>
	<label class="field">
		<span class="label">{azure ? 'Resource endpoint' : 'Base URL'}</span>
		<input
			class="input mono"
			bind:value={draft.baseUrl}
			oninput={() => syncPrivate(draft)}
			placeholder={azure ? 'https://<resource>.openai.azure.com' : 'http://localhost:4000/v1'}
			spellcheck="false"
			autocapitalize="off"
			autocomplete="off"
		/>
		{#if !azure}<span class="hint">Must expose <span class="mono">/chat/completions</span>; usually ends in <span class="mono">/v1</span>.</span>{/if}
	</label>

	<div class="field full">
		<span class="label">API key</span>
		{#if draft.keepKey}
			<div class="callout keyrow">
				<KeyRound class="muted" />
				<span class="small grow">Key stored in {store} · ••••{draft.keyHint}</span>
				<button class="btn sm" type="button" onclick={() => (draft.keepKey = false)} data-tip="Enter a new key; the old one is replaced when you save">Replace</button>
			</div>
		{:else}
			<div class="input-group">
				<input
					class="input mono"
					type={reveal ? 'text' : 'password'}
					bind:value={draft.apiKey}
					placeholder={azure ? 'Paste Key 1 or Key 2' : 'sk-… (leave empty if the endpoint needs none)'}
					autocomplete="off"
					spellcheck="false"
					data-secret
				/>
				<button class="btn ghost icon sm" type="button" aria-label={reveal ? 'Hide key' : 'Show key'} data-tip={reveal ? 'Hide the key' : 'Show the key'} onclick={() => (reveal = !reveal)}>
					{#if reveal}<EyeOff />{:else}<Eye />{/if}
				</button>
				{#if draft.keyHint}
					<button class="btn ghost sm" type="button" onclick={() => ((draft.keepKey = true), (draft.apiKey = ''))} data-tip="Keep the key already saved">Keep stored</button>
				{/if}
			</div>
			<span class="hint row" style="gap:5px"><Lock class="icon-sm" />Saved to {store}, never to project files, the database or logs.</span>
		{/if}
	</div>

	{#if azure}
		<label class="field">
			<span class="label">API version</span>
			<input class="input mono" list="azure-versions" bind:value={draft.azureApiVersion} disabled={draft.azureV1Route} />
			<datalist id="azure-versions">
				{#each AZURE_API_VERSIONS as v (v)}<option value={v}></option>{/each}
			</datalist>
		</label>
		<div class="field">
			<span class="label">Route</span>
			<label class="row" style="height:32px;gap:10px">
				<span class="switch"><input type="checkbox" bind:checked={draft.azureV1Route} /><span></span></span>
				<span class="small">Use v1 route <span class="mono xs subtle">/openai/v1</span></span>
			</label>
		</div>
		<label class="field full">
			<span class="label">Deployment names</span>
			<input class="input mono" bind:value={draft.models} placeholder="gpt-4.1, gpt-4.1-mini, gpt-4o" spellcheck="false" />
			<span class="hint">Comma-separated; each becomes a model. The first is used for the connection test. Kiln calls <span class="mono">{route}</span></span>
		</label>
	{:else}
		<label class="field full">
			<span class="label">Model to test with <span class="hint">Optional</span></span>
			<input class="input mono" bind:value={draft.models} placeholder="Picked from the endpoint's model list if empty" spellcheck="false" />
		</label>
	{/if}

	<div class="field full">
		<div class="row"><span class="label">Extra headers</span><span class="hint">Optional, e.g. a team or virtual-key header</span></div>
		{#if draft.headers.length}
			<div class="col" style="gap:8px">
				{#each draft.headers as h, i (i)}
					<div class="hdr-row">
						<input class="input mono" bind:value={h.name} placeholder="Header name" spellcheck="false" aria-label="Header name" />
						<input
							class="input mono"
							type={h.secret ? 'password' : 'text'}
							bind:value={h.value}
							placeholder={h.secret && h.stored ? '•••• stored — type to replace' : 'Value'}
							spellcheck="false"
							autocomplete="off"
							aria-label="Header value"
						/>
						<button
							class="btn ghost icon"
							class:active={h.secret}
							type="button"
							data-tip={h.secret ? 'Secret: the value is saved encrypted, like the API key' : 'Not secret: the value is stored in settings'}
							aria-label="Toggle secret"
							onclick={() => (h.secret = !h.secret)}
						>
							{#if h.secret}<Lock />{:else}<LockOpen />{/if}
						</button>
						<button class="btn ghost icon" type="button" aria-label="Remove header" data-tip="Remove this header" onclick={() => draft.headers.splice(i, 1)}><X /></button>
					</div>
				{/each}
			</div>
		{/if}
		<div><button class="btn sm" type="button" onclick={addHeader} data-tip="Send an extra HTTP header with every request"><Plus />Add header</button></div>
	</div>

	<div class="field full">
		<label class="row" style="gap:10px">
			<span class="switch">
				<input type="checkbox" bind:checked={draft.allowPrivateNetwork} onchange={() => (draft.privateTouched = true)} />
				<span></span>
			</span>
			<span class="small"><b>Allow local network</b> <span class="muted">— needed for localhost, 10.x, 172.16–31.x and 192.168.x endpoints and plain http.</span></span>
		</label>
	</div>
</div>

<style>
	.form-grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 14px;
	}
	.form-grid .full {
		grid-column: 1 / -1;
	}
	.hdr-row {
		display: grid;
		grid-template-columns: 1fr 1.4fr 30px 30px;
		gap: 8px;
	}
	.keyrow {
		padding: 8px 12px;
		align-items: center;
	}
	@media (max-width: 620px) {
		.form-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
