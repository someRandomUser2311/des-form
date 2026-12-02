<script lang="ts">
	import type { Snippet } from 'svelte';

	let { title, children, actions }: { title: string; children?: Snippet; actions?: Snippet } =
		$props();
</script>

<div class="page-head">
	<div class="grow">
		<h1>{title}</h1>
		{#if children}<p class="muted">{@render children()}</p>{/if}
	</div>
	{@render actions?.()}
</div>
