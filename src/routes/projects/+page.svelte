<script lang="ts">
	import { goto } from '$app/navigation';
	import { Ellipsis, FolderInput, FolderOpen, LayoutGrid, LayoutTemplate, List, Plus, Search, SearchX, Sparkles, TriangleAlert } from '@lucide/svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import { onMount } from 'svelte';
	import { importProject, pickFolder, type ProjectInfo, type ProjectKind } from '#lib/ipc/projects.ts';
	import { filterProjects, KINDS, kindMeta, type SortKey } from '#lib/projects/meta.ts';
	import ProjectActions from '#lib/projects/ProjectActions.svelte';
	import { projects } from '#lib/projects/store.svelte.ts';
	import Thumb from '#lib/projects/Thumb.svelte';
	import { ago } from '#lib/settings/format.ts';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	const VIEW_KEY = 'kiln.projects.view';

	let q = $state('');
	let kind = $state<ProjectKind | 'all'>('all');
	let sort = $state<SortKey>('edited');
	let view = $state<'grid' | 'list'>('grid');
	let actions: ProjectActions | undefined = $state();
	let searchEl: HTMLInputElement | undefined = $state();
	let openMenuId = $state<string | null>(null);

	const list = $derived(filterProjects(projects.items, { q, kind, sort }, projects.systems));

	onMount(() => {
		try {
			const v = localStorage.getItem(VIEW_KEY);
			if (v === 'list' || v === 'grid') view = v;
		} catch {
			/* storage unavailable */
		}
		void projects.refresh();
	});

	function setView(v: 'grid' | 'list') {
		view = v;
		try {
			localStorage.setItem(VIEW_KEY, v);
		} catch {
			/* storage unavailable */
		}
	}

	function open(info: ProjectInfo) {
		if (info.missing) {
			toasts.show(`The folder for “${info.project.name}” is missing. Import it again from its new location.`, 'error');
			return;
		}
		void goto(`/studio/${info.project.id}`);
	}

	function more(e: MouseEvent, info: ProjectInfo) {
		e.stopPropagation();
		openMenuId = info.project.id;
		actions?.show(info, (e.currentTarget as HTMLElement).getBoundingClientRect());
	}

	async function importFolder() {
		const dir = await pickFolder('Import a folder with an index.html');
		if (!dir) return;
		try {
			const info = await importProject(dir);
			projects.upsert(info);
			toasts.show(`Imported “${info.project.name}”`, 'success');
			await goto(`/studio/${info.project.id}`);
		} catch (e) {
			toasts.show(`Couldn't import: ${(e as Error).message}`, 'error');
		}
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'f' && (e.metaKey || e.ctrlKey)) {
			e.preventDefault();
			searchEl?.focus();
		}
	}

	function cardKey(e: KeyboardEvent, info: ProjectInfo) {
		if (e.key === 'Enter' && e.target === e.currentTarget) open(info);
	}
</script>

<svelte:window onkeydown={onKey} />

<main class="main">
	<div class="titlebar" data-tauri-drag-region>
		<span class="spacer"></span>
		<button class="btn ghost icon sm" data-tip="Import a folder of HTML and CSS as a project" aria-label="Import folder" onclick={importFolder} disabled={!isTauri()}>
			<FolderOpen />
		</button>
		<a class="btn sm primary" href="/" data-tip="Start a new design from a brief"><Plus />New design</a>
	</div>
	<div class="page">
		<div class="page-inner">
			<div class="page-head">
				<div>
					<h1>Projects {#if projects.items.length}<span class="subtle count">{projects.items.length}</span>{/if}</h1>
					<p class="muted">Every project is a folder of plain HTML, CSS and JS on your disk.</p>
				</div>
			</div>

			{#if projects.error}
				<div class="callout danger" style="margin-bottom:16px">
					<span class="icon-sm"><TriangleAlert /></span><span class="small">{projects.error}</span>
				</div>
			{/if}

			{#if projects.loaded && projects.items.length === 0}
				<div class="card">
					<EmptyState icon={LayoutTemplate} title="No projects yet">
						Describe what you want to make — a landing page, a dashboard, a deck — and Kiln will draft it
						with your design system. You can then refine it with chat, direct edits and comments.
						{#snippet actions()}
							<a class="btn primary lg" href="/"><Sparkles />Start a new design</a>
							<button class="btn lg" onclick={importFolder} disabled={!isTauri()}><FolderInput />Import folder</button>
						{/snippet}
					</EmptyState>
				</div>
			{:else if projects.items.length}
				<div class="toolbar">
					<div class="input-group search">
						<span class="addon"><span class="icon-sm"><Search /></span></span>
						<input class="input" bind:this={searchEl} bind:value={q} placeholder="Search projects" aria-label="Search projects" style="padding-left:0" />
						<span class="addon"><span class="kbd">⌘F</span></span>
					</div>
					<div class="row chips" role="radiogroup" aria-label="Type">
						<button class="chip sm" class:on={kind === 'all'} role="radio" aria-checked={kind === 'all'} data-tip="Show every type" onclick={() => (kind = 'all')}>All</button>
						{#each KINDS as k (k.kind)}
							<button class="chip sm" class:on={kind === k.kind} role="radio" aria-checked={kind === k.kind} data-tip="Only {k.label.toLowerCase()}s" onclick={() => (kind = k.kind)}>
								{k.short}
							</button>
						{/each}
					</div>
					<span class="spacer"></span>
					<select class="select sort" bind:value={sort} aria-label="Sort" data-tip="Sort projects">
						<option value="edited">Last edited</option>
						<option value="name">Name</option>
						<option value="created">Created</option>
					</select>
					<div class="seg sm" role="radiogroup" aria-label="View">
						<button class:on={view === 'grid'} role="radio" aria-checked={view === 'grid'} data-tip="Show as cards" aria-label="Grid" onclick={() => setView('grid')}>
							<span class="icon-sm"><LayoutGrid /></span>
						</button>
						<button class:on={view === 'list'} role="radio" aria-checked={view === 'list'} data-tip="Show as a table" aria-label="List" onclick={() => setView('list')}>
							<span class="icon-sm"><List /></span>
						</button>
					</div>
				</div>

				{#if !list.length}
					<div class="empty no-results">
						<div class="empty-icon"><SearchX /></div>
						<strong style="color:var(--text)">No projects match “{q || kindMeta(kind as ProjectKind).label}”</strong>
						<span class="small">Try a different search or filter.</span>
					</div>
				{:else if view === 'grid'}
					<div class="pgrid">
						{#each list as info (info.project.id)}
							{@const p = info.project}
							{@const sys = projects.system(p.designSystemId)}
							{@const K = kindMeta(p.kind)}
							<div class="pcard" class:missing={info.missing} tabindex="0" role="link" aria-label={p.name} onclick={() => open(info)} onkeydown={(e) => cardKey(e, info)}>
								<div class="thumb"><Thumb kind={p.kind} system={sys} /></div>
								{#if info.missing}<span class="badge warning cbadge" data-tip="The folder was moved or deleted outside Kiln">Folder missing</span>{/if}
								<button
									class="btn icon sm more"
									class:open={openMenuId === p.id}
									aria-label="More actions for {p.name}" data-tip="Open, rename, duplicate, export or trash"
									aria-haspopup="menu"
									onclick={(e) => more(e, info)}
								>
									<Ellipsis />
								</button>
								<div class="meta">
									<div class="row"><span class="name truncate grow">{p.name}</span></div>
									<div class="sub">
										<span class="badge"><K.icon />{K.short}</span>
										{#if sys}<span class="row ds"><span class="swatch" style:background={sys.swatches.accent}></span>{sys.name}</span>{/if}
									</div>
									<div class="sub"><span class="truncate mono">{info.folder}</span><span class="sep-dot"></span><span class="nowrap">Edited {ago(p.updatedAt)}</span></div>
								</div>
							</div>
						{/each}
					</div>
				{:else}
					<div class="ltable">
						<table class="table">
							<thead>
								<tr><th style="width:50%">Name</th><th>Type</th><th>Design system</th><th>Edited</th><th></th></tr>
							</thead>
							<tbody>
								{#each list as info (info.project.id)}
									{@const p = info.project}
									{@const sys = projects.system(p.designSystemId)}
									{@const K = kindMeta(p.kind)}
									<tr onclick={() => open(info)} class:missing={info.missing}>
										<td>
											<div class="row">
												<div class="lthumb"><div class="lthumb-in"><Thumb kind={p.kind} system={sys} /></div></div>
												<div style="min-width:0">
													<a href="/studio/{p.id}" class="lname" onclick={(e) => { e.preventDefault(); }}>{p.name}</a>
													<div class="xs subtle mono truncate">{info.folder}{info.missing ? ' · missing' : ''}</div>
												</div>
											</div>
										</td>
										<td><span class="badge"><K.icon />{K.short}</span></td>
										<td>{#if sys}<span class="row ds"><span class="swatch" style:background={sys.swatches.accent}></span>{sys.name}</span>{:else}<span class="subtle">—</span>{/if}</td>
										<td class="muted small nowrap">{ago(p.updatedAt)}</td>
										<td style="text-align:right">
											<button class="btn ghost icon sm" aria-label="More actions for {p.name}" data-tip="Open, rename, duplicate, export or trash" aria-haspopup="menu" onclick={(e) => more(e, info)}><Ellipsis /></button>
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			{/if}
		</div>
	</div>
</main>

<ProjectActions bind:this={actions} />

<svelte:document onpointerup={() => (openMenuId = null)} />

<style>
	.count {
		font-weight: 500;
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: 10px;
		flex-wrap: wrap;
		padding-bottom: 18px;
	}
	.search {
		width: 260px;
	}
	.sort {
		width: 150px;
	}
	.chips {
		gap: 6px;
	}
	.pgrid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
		gap: 18px;
	}
	.pcard {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 8px 8px 12px;
		border-radius: var(--r-lg);
		cursor: pointer;
		transition: background 0.12s;
		outline: none;
	}
	.pcard:hover,
	.pcard:focus-visible {
		background: var(--surface-2);
	}
	.pcard:focus-visible .thumb {
		box-shadow: 0 0 0 3px var(--accent-soft);
		border-color: var(--accent);
	}
	.pcard:hover .thumb {
		border-color: var(--border-strong);
		box-shadow: var(--shadow-md);
	}
	.pcard .thumb {
		transition:
			box-shadow 0.15s,
			border-color 0.15s;
	}
	.pcard.missing .thumb {
		opacity: 0.5;
		filter: grayscale(1);
	}
	.meta {
		padding: 0 4px;
		display: flex;
		flex-direction: column;
		gap: 5px;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		font-size: 13.5px;
	}
	.sub {
		display: flex;
		align-items: center;
		gap: 6px;
		color: var(--text-3);
		font-size: 12px;
		min-width: 0;
	}
	.sub .mono {
		font-size: 11px;
	}
	.badge :global(svg) {
		width: 11px;
		height: 11px;
	}
	.ds {
		gap: 5px;
	}
	.ds .swatch {
		width: 12px;
		height: 12px;
		border-radius: 3px;
	}
	.more {
		position: absolute;
		top: 16px;
		right: 16px;
		opacity: 0;
		transition: opacity 0.12s;
	}
	.pcard:hover .more,
	.pcard:focus-within .more,
	.more.open {
		opacity: 1;
	}
	.cbadge {
		position: absolute;
		top: 16px;
		left: 16px;
		box-shadow: var(--shadow-sm);
	}
	.sep-dot {
		width: 3px;
		height: 3px;
		border-radius: 50%;
		background: var(--text-3);
		flex: none;
	}
	.nowrap {
		white-space: nowrap;
	}
	.ltable {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--r-lg);
		overflow: hidden;
	}
	.ltable tbody tr {
		cursor: pointer;
	}
	.ltable tbody tr:hover td {
		background: var(--surface-2);
	}
	.ltable tr.missing td {
		opacity: 0.6;
	}
	.lname {
		font-weight: 560;
		color: var(--text);
	}
	.lthumb {
		width: 54px;
		height: 34px;
		border-radius: 5px;
		overflow: hidden;
		position: relative;
		border: 1px solid var(--border);
		background: var(--canvas);
		flex: none;
	}
	.lthumb-in {
		position: absolute;
		top: 0;
		left: 0;
		width: 225px;
		height: 141px;
		transform: scale(0.24);
		transform-origin: top left;
	}
	.no-results {
		padding: 48px 0;
	}
</style>
