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
	import type { Component } from 'svelte';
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
	<p class="xs subtle recent-empty">Designs you open show up here.</p>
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
	.roles {
		margin-top: 8px;
		padding: 8px;
		border-radius: 8px;
		background: var(--surface);
		border: 1px solid var(--border);
		color: var(--text);
	}
</style>
