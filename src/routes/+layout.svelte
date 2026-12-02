<script lang="ts">
	import '@fontsource/instrument-serif/400.css';
	import '@fontsource-variable/jetbrains-mono';
	import '@fontsource-variable/inter';
	import '#lib/styles/app.css';
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import Sidebar from '#lib/shell/Sidebar.svelte';
	import { isFullBleed } from '#lib/shell/nav.ts';
	import { theme } from '#lib/shell/theme.svelte.ts';

	let { children } = $props();

	onMount(() => theme.init());

	const fullBleed = $derived(isFullBleed(page.url.pathname));
</script>

<div class="app" class:no-sidebar={fullBleed}>
	{#if !fullBleed}<Sidebar />{/if}
	{@render children()}
</div>
