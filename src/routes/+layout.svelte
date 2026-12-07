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
	import Toasts from '#lib/ui/Toasts.svelte';
	import Tooltip from '#lib/ui/Tooltip.svelte';
	import TourLayer from '#lib/tour/TourLayer.svelte';
	import { help } from '#lib/tour/tour.svelte.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { budgetStatus } from '#lib/ipc/usage.ts';
	import { shouldWarn, warnText } from '#lib/usage/budget.ts';

	let { children } = $props();

	/** Soft-limit check: at start, every few minutes and when the window comes back. */
	async function checkBudget() {
		try {
			const s = await budgetStatus();
			if (s && shouldWarn(s)) toasts.show(warnText(s), s.over ? 'error' : 'info', 8000);
		} catch {
			/* not fatal: the Usage page shows the same numbers */
		}
	}

	onMount(() => {
		if (!isTauri()) return;
		const t = setTimeout(checkBudget, 3000);
		const iv = setInterval(checkBudget, 5 * 60_000);
		window.addEventListener('focus', checkBudget);
		return () => {
			clearTimeout(t);
			clearInterval(iv);
			window.removeEventListener('focus', checkBudget);
		};
	});

	onMount(() => {
		theme.init();
		if (!isTauri() || page.url.pathname !== '/') return;
		void (async () => {
			// Dev: `KILN_DEV_OPEN=/folder npm run tauri dev` opens the preview spike directly.
			if (import.meta.env.DEV) {
				const dev = await commands.devStartup();
				if (dev?.selftest) return goto('/dev/selftest');
				if (dev?.openFolder) return goto('/dev/preview');
			}
			// First launch: no providers and onboarding not finished or skipped.
			const [settings, providers] = await Promise.all([commands.appSettings(), commands.listProviders()]);
			if (!settings.onboarded && providers.length === 0) await goto('/onboarding');
		})();
	});

	const fullBleed = $derived(isFullBleed(page.url.pathname));
</script>

<!-- A running tour is modal: the app behind it is inert. -->
<div class="app" class:no-sidebar={fullBleed} inert={!!help.active}>
	{#if !fullBleed}<Sidebar />{/if}
	{@render children()}
</div>
<Toasts />
<Tooltip />
<TourLayer />
