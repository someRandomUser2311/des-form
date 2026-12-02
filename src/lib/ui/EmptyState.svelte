<script lang="ts">
	import type { Component, Snippet } from 'svelte';

	let {
		icon: Icon,
		title,
		children,
		actions
	}: { icon: Component; title: string; children?: Snippet; actions?: Snippet } = $props();
</script>

<div class="empty">
	<div class="empty-icon"><Icon /></div>
	<h2 style="color:var(--text)">{title}</h2>
	{#if children}<p style="max-width:400px">{@render children()}</p>{/if}
	{#if actions}<div class="row" style="margin-top:6px">{@render actions()}</div>{/if}
</div>
