<script lang="ts">
	import { Activity, Check as CheckIcon, Image, KeyRound, Minus, Wrench, X } from '@lucide/svelte';
	import type { Component } from 'svelte';
	import type { Check, CheckKind } from '#lib/ipc/llm.ts';

	interface Props {
		checks: Check[];
		running: boolean;
		/** Shown under the list once a model was tested. */
		model?: string | null;
	}

	let { checks, running, model = null }: Props = $props();

	const ROWS: { kind: CheckKind; label: string; icon: Component }[] = [
		{ kind: 'auth', label: 'Reachable and key accepted', icon: KeyRound },
		{ kind: 'stream', label: 'Streaming', icon: Activity },
		{ kind: 'tools', label: 'Tool calling', icon: Wrench },
		{ kind: 'vision', label: 'Image input (vision)', icon: Image }
	];

	const byKind = $derived(new Map(checks.map((c) => [c.kind, c])));
	/** The first check without a result is the one running. */
	const current = $derived(running ? ROWS.find((r) => !byKind.has(r.kind))?.kind : undefined);
	const stopped = $derived(!running && checks.some((c) => c.ok === false));
</script>

<div class="checks">
	{#each ROWS as r (r.kind)}
		{@const c = byKind.get(r.kind)}
		<div class="check-row" data-check={r.kind}>
			<span
				class="check-state"
				class:ok={c?.ok === true}
				class:fail={c?.ok === false}
				class:warn={c && c.ok === null}
			>
				{#if c?.ok === true}<CheckIcon class="icon-sm" />{:else if c?.ok === false}<X class="icon-sm" />{:else if current === r.kind}<span
						class="spin"
					></span>{:else if c}<Minus class="icon-sm" />{:else}<r.icon class="icon-sm" />{/if}
			</span>
			<div class="grow">
				<div class="small" style="font-weight:560">{r.label}</div>
				<div class="xs subtle detail">
					{#if c}{c.detail}{:else if current === r.kind}Checking…{:else if stopped}Skipped{:else}Not run yet{/if}
				</div>
			</div>
			{#if c}<span class="xs subtle mono">{c.ms} ms</span>{/if}
		</div>
	{/each}
</div>
{#if model}<p class="xs subtle">Tested with <span class="mono">{model}</span>.</p>{/if}

<style>
	.checks {
		display: flex;
		flex-direction: column;
		border: 1px solid var(--border);
		border-radius: var(--r-lg);
		overflow: hidden;
		background: var(--surface);
	}
	.check-row {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 10px 14px;
		border-bottom: 1px solid var(--border);
	}
	.check-row:last-child {
		border-bottom: 0;
	}
	.check-state {
		width: 22px;
		height: 22px;
		border-radius: 50%;
		display: grid;
		place-items: center;
		flex: none;
		background: var(--surface-2);
		color: var(--text-3);
	}
	.check-state.ok {
		background: var(--success-soft);
		color: var(--success);
	}
	.check-state.warn {
		background: var(--warning-soft);
		color: var(--warning);
	}
	.check-state.fail {
		background: var(--danger-soft);
		color: var(--danger);
	}
	.detail {
		overflow-wrap: anywhere;
	}
	.spin {
		width: 12px;
		height: 12px;
		border-radius: 50%;
		border: 2px solid var(--border-strong);
		border-top-color: var(--accent);
		animation: spin 0.7s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
