<!--
	A floating .menu anchored to a rect (usually the button that opened it).
	Closes on outside click, Escape, scroll or resize.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		anchor: DOMRect | null;
		/** Align the menu's right edge with the anchor's right edge. */
		alignRight?: boolean;
		width?: number;
		onclose: () => void;
		children: Snippet;
	}

	let { anchor, alignRight = false, width = 220, onclose, children }: Props = $props();
	let el: HTMLDivElement | undefined = $state();
	let pos = $state({ x: 0, y: 0 });

	$effect(() => {
		if (!anchor) return;
		const h = el?.offsetHeight ?? 0;
		let x = alignRight ? anchor.right - width : anchor.left;
		let y = anchor.bottom + 4;
		x = Math.max(8, Math.min(x, window.innerWidth - width - 8));
		if (h && y + h > window.innerHeight - 8) y = Math.max(8, anchor.top - h - 4);
		pos = { x, y };
		queueMicrotask(() => el?.querySelector<HTMLElement>('button:not([disabled]), a')?.focus());
	});

	function onDown(e: PointerEvent) {
		const t = e.target as Element;
		// The trigger (marked aria-expanded) toggles the menu itself.
		if (anchor && el && !el.contains(t) && !t.closest?.('[aria-expanded="true"]')) onclose();
	}
	function onKey(e: KeyboardEvent) {
		if (!anchor) return;
		if (e.key === 'Escape') {
			e.stopPropagation();
			onclose();
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			const items = [...(el?.querySelectorAll<HTMLElement>('button:not([disabled]), a') ?? [])];
			const i = items.indexOf(document.activeElement as HTMLElement);
			const n = items.length;
			items[(i + (e.key === 'ArrowDown' ? 1 : n - 1)) % n]?.focus();
		}
	}
</script>

<svelte:window onpointerdown={onDown} onkeydown={onKey} onresize={() => anchor && onclose()} />

{#if anchor}
	<!-- Keys are handled on the window (Escape, arrows); Enter/Space click the focused item. -->
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<div
		class="menu pop"
		role="menu"
		tabindex="-1"
		bind:this={el}
		style:left="{pos.x}px"
		style:top="{pos.y}px"
		style:width="{width}px"
		onclick={(e) => (e.target as HTMLElement).closest('button, a') && onclose()}
	>
		{@render children()}
	</div>
{/if}

<style>
	.pop {
		position: fixed;
		z-index: 70;
	}
</style>
