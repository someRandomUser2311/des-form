<script lang="ts">
	import { CircleCheck, Info, OctagonAlert } from '@lucide/svelte';
	import { toasts } from './toast.svelte.ts';
</script>

<div class="toast-wrap" aria-live="polite">
	{#each toasts.items as t (t.id)}
		<button class="toast" class:error={t.kind === 'error'} onclick={() => toasts.dismiss(t.id)}>
			{#if t.kind === 'success'}<CircleCheck />{:else if t.kind === 'error'}<OctagonAlert />{:else}<Info />{/if}
			<span>{t.text}</span>
		</button>
	{/each}
</div>

<style>
	.toast {
		border: 0;
		cursor: pointer;
		font: inherit;
		max-width: min(560px, calc(100vw - 48px));
		text-align: left;
	}
	.toast.error {
		background: var(--danger);
		color: #fff;
	}
</style>
