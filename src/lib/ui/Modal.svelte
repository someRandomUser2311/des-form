<script lang="ts">
	import { X } from '@lucide/svelte';
	import type { Snippet } from 'svelte';

	interface Props {
		open: boolean;
		title: string;
		subtitle?: string;
		width?: number;
		/** Closing is refused while busy (e.g. a test is running). */
		busy?: boolean;
		onclose: () => void;
		children: Snippet;
		foot?: Snippet;
	}

	let { open, title, subtitle, width = 560, busy = false, onclose, children, foot }: Props = $props();

	let dialog: HTMLDivElement | undefined = $state();

	function close() {
		if (!busy) onclose();
	}

	function onKey(e: KeyboardEvent) {
		if (open && e.key === 'Escape') {
			e.stopPropagation();
			close();
		}
	}

	$effect(() => {
		if (open) queueMicrotask(() => dialog?.querySelector<HTMLElement>('input, select, textarea, button.primary')?.focus());
	});
</script>

<svelte:window onkeydown={onKey} />

{#if open}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay open" onclick={(e) => e.target === e.currentTarget && close()}>
		<div class="modal" style:width="min({width}px, 100%)" role="dialog" aria-modal="true" aria-label={title} bind:this={dialog}>
			<div class="modal-head">
				<div class="grow">
					<h2>{title}</h2>
					{#if subtitle}<div class="mono small muted">{subtitle}</div>{/if}
				</div>
				<button class="btn ghost icon sm" aria-label="Close" data-tip="Close  Esc" onclick={close} disabled={busy}><X /></button>
			</div>
			<div class="modal-body">{@render children()}</div>
			{#if foot}<div class="modal-foot">{@render foot()}</div>{/if}
		</div>
	</div>
{/if}
