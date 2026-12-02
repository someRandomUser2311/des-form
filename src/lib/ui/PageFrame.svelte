<script lang="ts">
	import type { Snippet } from 'svelte';

	let { toolbar, children }: { toolbar?: Snippet; children: Snippet } = $props();
</script>

<main class="main">
	<div class="titlebar" data-tauri-drag-region>
		<span class="spacer"></span>
		{@render toolbar?.()}
	</div>
	<div class="page">
		<div class="page-inner">
			{@render children()}
		</div>
	</div>
</main>
