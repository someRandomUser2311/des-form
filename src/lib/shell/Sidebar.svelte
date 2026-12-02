<script lang="ts">
	import { page } from '$app/state';
	import {
		Activity,
		BookOpen,
		ChevronsUpDown,
		House,
		LayoutGrid,
		Palette,
		Plus,
		Search,
		Settings
	} from '@lucide/svelte';
	import { onMount, type Component } from 'svelte';
	import { recentProjects } from '#lib/projects/meta.ts';
	import { projects } from '#lib/projects/store.svelte.ts';
	import { activeNav, MAIN_NAV, type NavKey } from './nav';

	const icons: Record<NavKey, Component> = {
		home: House,
		projects: LayoutGrid,
		'design-systems': Palette,
		library: BookOpen,
		usage: Activity,
		settings: Settings
	};

	const active = $derived(activeNav(page.url.pathname));
	const recent = $derived(recentProjects(projects.items, 6));

	onMount(() => {
		if (!projects.loaded) void projects.refresh();
	});
</script>

<aside class="sidebar">
	<div class="titlebar has-traffic" data-tauri-drag-region></div>
	<div class="brand">
		<div class="brand-mark">K</div>
		Kiln<span class="spacer"></span>
		<button class="btn ghost icon sm" data-tip="Search  ⌘K" aria-label="Search"><Search /></button>
	</div>
	<div class="new-wrap">
		<a class="btn dark new" href="/"><Plus />New design</a>
	</div>
	<nav class="nav">
		{#each MAIN_NAV as item (item.key)}
			{@const Icon = icons[item.key]}
			<a href={item.href} class:active={active === item.key}><Icon />{item.label}</a>
		{/each}
	</nav>
	<div class="nav-label">Recent</div>
	{#if recent.length}
		<nav class="nav recent">
			{#each recent as r (r.project.id)}
				{@const sys = projects.system(r.project.designSystemId)}
				<a href="/studio/{r.project.id}" title={r.project.name}>
					<span class="rdot" style:background={sys?.swatches.accent ?? 'var(--text-3)'}></span>
					<span class="truncate">{r.project.name}</span>
				</a>
			{/each}
		</nav>
	{:else}
		<p class="xs subtle recent-empty">Designs you open show up here.</p>
	{/if}
	<div class="sidebar-foot">
		<nav class="nav" style="padding:0">
			<a href="/settings" class:active={active === 'settings'}><Settings />Settings</a>
		</nav>
		<a href="/settings#roles" class="row roles">
			<span class="dot"></span>
			<span class="grow" style="min-width:0">
				<span class="small" style="display:block;font-weight:560">Model roles · Auto</span>
				<span class="xs subtle truncate" style="display:block">No models connected yet</span>
			</span>
			<span class="icon-sm subtle"><ChevronsUpDown /></span>
		</a>
	</div>
</aside>

<style>
	.new-wrap {
		padding: 0 12px 10px;
	}
	.new {
		width: 100%;
	}
	.recent-empty {
		padding: 0 16px;
	}
	.recent {
		overflow-y: auto;
		min-height: 0;
	}
	.rdot {
		width: 8px;
		height: 8px;
		border-radius: 3px;
		flex: none;
		margin: 0 4px;
	}
	.roles {
		margin-top: 8px;
		padding: 8px;
		border-radius: 8px;
		background: var(--surface);
		border: 1px solid var(--border);
		color: var(--text);
	}
</style>
