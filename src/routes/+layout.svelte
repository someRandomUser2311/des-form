<script lang="ts">
	import '@fontsource/instrument-serif/400.css';
	import '@fontsource-variable/jetbrains-mono';
	import '@fontsource-variable/inter';
	import '#lib/styles/app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { isTauri } from '@tauri-apps/api/core';
	import { commands } from '#lib/ipc/bindings.ts';
	import { onMount } from 'svelte';
	import Sidebar from '#lib/shell/Sidebar.svelte';
	import { isFullBleed } from '#lib/shell/nav.ts';
	import { theme } from '#lib/shell/theme.svelte.ts';

	let { children } = $props();

	onMount(() => {
		theme.init();
		// Dev: `KILN_DEV_OPEN=/folder npm run tauri dev` opens the preview spike directly.
		if (import.meta.env.DEV && isTauri() && page.url.pathname === '/') {
			commands.devStartup().then((s) => {
				if (s?.openFolder) void goto('/dev/preview');
			});
		}
	});

	const fullBleed = $derived(isFullBleed(page.url.pathname));
</script>

<div class="app" class:no-sidebar={fullBleed}>
	{#if !fullBleed}<Sidebar />{/if}
	{@render children()}
</div>
