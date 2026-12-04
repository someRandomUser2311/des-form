<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		Activity,
		BookOpen,
		CircleHelp,
		Compass,
		ChevronsUpDown,
		House,
		LayoutGrid,
		MessageSquareText,
		Palette,
		Plus,
		RotateCcw,
		Search,
		Settings
	} from '@lucide/svelte';
	import { onMount, type Component } from 'svelte';
	import { recentProjects } from '#lib/projects/meta.ts';
	import { projects } from '#lib/projects/store.svelte.ts';
	import { help } from '#lib/tour/tour.svelte.ts';
	import PopMenu from '#lib/ui/PopMenu.svelte';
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

	const TIPS: Record<NavKey, string> = {
		home: 'Start a new design from a brief',
		projects: 'All your designs: open, rename, duplicate, export',
		'design-systems': 'Colours, type and components the agent designs with',
		library: 'Starting templates and craft guides',
		usage: 'Tokens, requests and cost of every model call',
		settings: 'Providers, models, roles, agent limits and privacy'
	};

	let helpAnchor = $state<DOMRect | null>(null);

	onMount(() => {
		if (!projects.loaded) void projects.refresh();
	});

	async function appTour() {
		helpAnchor = null;
		if (page.url.pathname === '/') help.start('app');
		else {
			help.queue('app');
			await goto('/');
		}
	}

	async function studioTour() {
		helpAnchor = null;
		const p = recent[0]?.project;
		if (!p) return;
		help.queue('studio');
		await goto(`/studio/${p.id}`);
	}
</script>

<aside class="sidebar">
	<div class="titlebar has-traffic" data-tauri-drag-region></div>
	<div class="brand">
		<div class="brand-mark">K</div>
		Kiln<span class="spacer"></span>
		<button class="btn ghost icon sm" data-tip="Search · coming soon  ⌘K" aria-label="Search"><Search /></button>
	</div>
	<div class="new-wrap">
		<a class="btn dark new" href="/" data-tip="Describe a page and let the agent draft it" data-tip-side="right"><Plus />New design</a>
	</div>
	<nav class="nav">
		{#each MAIN_NAV as item (item.key)}
			{@const Icon = icons[item.key]}
			<a href={item.href} class:active={active === item.key} data-tour="nav.{item.key}" data-tip={TIPS[item.key]} data-tip-side="right"><Icon />{item.label}</a>
		{/each}
	</nav>
	<div class="nav-label">Recent</div>
	{#if recent.length}
		<nav class="nav recent">
			{#each recent as r (r.project.id)}
				{@const sys = projects.system(r.project.designSystemId)}
				<a href="/studio/{r.project.id}" data-tip="Open {r.project.name}" data-tip-side="right">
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
			<a href="/settings" class:active={active === 'settings'} data-tour="nav.settings" data-tip={TIPS.settings} data-tip-side="right"><Settings />Settings</a>
			<button
				class="help-btn"
				data-tour="nav.help"
				data-tip="Tours and tooltips"
				data-tip-side="right"
				aria-haspopup="menu"
				aria-expanded={!!helpAnchor}
				onclick={(e) => (helpAnchor = helpAnchor ? null : e.currentTarget.getBoundingClientRect())}
			>
				<CircleHelp />Help
			</button>
		</nav>
		<a href="/settings#roles" class="row roles" data-tour="nav.roles" data-tip="Choose which model does what" data-tip-side="right">
			<span class="dot"></span>
			<span class="grow" style="min-width:0">
				<span class="small" style="display:block;font-weight:560">Model roles · Auto</span>
				<span class="xs subtle truncate" style="display:block">No models connected yet</span>
			</span>
			<span class="icon-sm subtle"><ChevronsUpDown /></span>
		</a>
	</div>
</aside>

<PopMenu anchor={helpAnchor} width={250} onclose={() => (helpAnchor = null)}>
	<div class="menu-label">Help</div>
	<button role="menuitem" onclick={appTour}><Compass />Take the Kiln tour</button>
	<button role="menuitem" onclick={studioTour} disabled={!recent.length} title={recent.length ? undefined : 'Open or create a project first'}>
		<MessageSquareText />Take the Studio tour
	</button>
	<div class="sep"></div>
	<button role="menuitemcheckbox" aria-checked={help.tips} onclick={() => help.setTips(!help.tips)}>
		<span class="check">{#if help.tips}✓{/if}</span>Show tooltips
	</button>
	<button role="menuitem" onclick={() => ((helpAnchor = null), help.resetTours())} disabled={!help.seen.length}>
		<RotateCcw />Show tours again
	</button>
</PopMenu>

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
	.help-btn[aria-expanded='true'] {
		background: var(--surface-3);
		color: var(--text);
	}
	.check {
		width: 16px;
		text-align: center;
		color: var(--accent);
		font-weight: 700;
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
