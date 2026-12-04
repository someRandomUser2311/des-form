<script lang="ts">
	import { goto } from '$app/navigation';
	import { ArrowRight, ArrowUp, BookOpen, ChevronDown, LayoutTemplate, LoaderCircle, Lock, Mail, Palette, Paperclip, X } from '@lucide/svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { libraryList, type Skill, type Template } from '#lib/ipc/library.ts';
	import { createProject, setDefaultDesignSystem, type ProjectKind } from '#lib/ipc/projects.ts';
	import { iconFor } from '#lib/library/icons.ts';
	import { EXAMPLES, KINDS, kindMeta, recentProjects } from '#lib/projects/meta.ts';
	import { projects } from '#lib/projects/store.svelte.ts';
	import Thumb from '#lib/projects/Thumb.svelte';
	import { ago } from '#lib/settings/format.ts';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { help } from '#lib/tour/tour.svelte.ts';

	let brief = $state('');
	let kind = $state<ProjectKind>('prototype');
	let dsId = $state<string | null>(null);
	let dsAnchor = $state<DOMRect | null>(null);
	let creating = $state(false);
	/** From the library's "Use": the agent follows this skill / the project starts from this template. */
	let skill = $state<Skill | null>(null);
	let template = $state<Template | null>(null);
	let textarea: HTMLTextAreaElement | undefined = $state();

	const inApp = isTauri();
	const ds = $derived(projects.system(dsId ?? projects.defaultSystem) ?? projects.systems[0]);
	const recent = $derived(recentProjects(projects.items, 4));

	async function fromLibrary() {
		const q = page.url.searchParams;
		const sid = q.get('skill');
		const tid = q.get('template');
		const ds = q.get('ds');
		if (ds) dsId = ds;
		if (!sid && !tid) return;
		try {
			const lib = await libraryList();
			skill = lib.skills.find((s) => s.id === sid) ?? null;
			template = lib.templates.find((t) => t.id === tid) ?? null;
			if (template) kind = template.kind;
		} catch {
			// Outside the app: nothing to preselect.
		}
	}

	function pickKind(k: ProjectKind) {
		kind = k;
		if (template && template.kind !== k) template = null;
	}

	onMount(() => {
		void projects.refresh();
		void fromLibrary();
		textarea?.focus();
		// First visit: the Kiln tour (after a first-launch redirect has had its chance).
		const t = setTimeout(() => help.maybeStart('app'), 500);
		return () => clearTimeout(t);
	});

	async function create() {
		if (creating || !inApp) return;
		creating = true;
		try {
			const info = await createProject({
				kind,
				designSystemId: ds?.id ?? null,
				brief: brief.trim() || null,
				skillId: skill?.id ?? null,
				templateId: template?.id ?? null
			});
			projects.upsert(info);
			await goto(`/studio/${info.project.id}`);
		} catch (e) {
			toasts.show(`Couldn't create the project: ${(e as Error).message}`, 'error');
			creating = false;
		}
	}

	function pickDs(id: string) {
		dsId = id;
		// The last design system picked becomes the default for next time.
		void setDefaultDesignSystem(id)
			.then(() => (projects.defaultSystem = id))
			.catch(() => {});
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
			e.preventDefault();
			void create();
		}
	}

	function useExample(ex: (typeof EXAMPLES)[number]) {
		brief = ex.brief;
		pickKind(ex.kind);
		textarea?.focus();
	}
</script>

<main class="main">
	<div class="titlebar" data-tauri-drag-region>
		<span class="spacer"></span>
		<a class="btn ghost sm" href="/library" data-tip="Start from a ready-made template instead"><span class="icon-sm"><BookOpen /></span>Browse templates</a>
	</div>
	<div class="page">
		<div class="home">
			<div class="hello">
				<h1>What are we designing today?</h1>
				<p>
					Describe it in a sentence or two. Kiln drafts it in your design system, then you refine it
					with chat, edits and comments.
				</p>
			</div>

			<div class="composer" data-tour="home.brief">
				{#if creating}
					<div class="creating"><span class="spin"><LoaderCircle /></span>Creating project…</div>
				{/if}
				{#if skill || template}
					<div class="using" data-testid="home-using">
						{#if skill}
							{@const Icon = iconFor(skill.icon)}
							<span class="chip sm on" data-tip="The agent follows this skill on every run in the project">
								<span class="icon-sm"><Icon /></span>Skill: {skill.name}
								<button class="x" aria-label="Don't use {skill.name}" onclick={() => (skill = null)}><X /></button>
							</span>
						{/if}
						{#if template}
							<span class="chip sm on" data-tip="The project starts from this template">
								<span class="icon-sm"><LayoutTemplate /></span>Template: {template.name}
								<button class="x" aria-label="Don't use {template.name}" onclick={() => (template = null)}><X /></button>
							</span>
						{/if}
					</div>
				{/if}
				<textarea
					bind:this={textarea}
					bind:value={brief}
					onkeydown={onKey}
					aria-label="Describe your design"
					placeholder="e.g. A pricing page for a bike-repair subscription. Three tiers, FAQ, warm and friendly."
				></textarea>
				<div class="types" role="radiogroup" aria-label="Project type" data-tour="home.types">
					{#each KINDS as k (k.kind)}
						<button class="chip" class:on={kind === k.kind} role="radio" aria-checked={kind === k.kind} data-tip={k.tip} onclick={() => pickKind(k.kind)}>
							<span class="icon-sm"><k.icon /></span>{k.label}
						</button>
					{/each}
				</div>
				<div class="bar">
					<button class="btn ghost icon sm" data-tip="Reference images for a new project · coming soon" aria-label="Attach" disabled><Paperclip /></button>
					<button
						class="pick"
						aria-haspopup="menu"
						aria-expanded={!!dsAnchor}
						aria-label="Design system"
						data-tour="home.ds"
						data-tip="Design system the agent must follow"
						onclick={(e) => (dsAnchor = dsAnchor ? null : e.currentTarget.getBoundingClientRect())}
					>
						{#if ds}<span class="swatch" style:background={ds.swatches.accent}></span>{ds.name}{:else}Design system{/if}
						<span class="icon-sm"><ChevronDown /></span>
					</button>
					<span class="spacer"></span>
					<button class="btn primary go" onclick={create} disabled={creating || !inApp} data-tip={inApp ? 'Create the project and start the first draft  ⌘↵' : 'Open in the Kiln app'}>
						<ArrowUp />Create
					</button>
				</div>
			</div>
			<div class="row xs subtle hints">
				<span><span class="kbd">⌘</span> <span class="kbd">↵</span> create</span>
				<span><span class="icon-sm lock"><Lock /></span> Files stay in ~/Documents/Kiln Projects</span>
			</div>

			<div class="examples" data-tour="home.examples">
				{#each EXAMPLES as ex (ex.brief)}
					{@const Icon = ex.title === 'Email' ? Mail : kindMeta(ex.kind).icon}
					<button class="ex" onclick={() => useExample(ex)} data-tip="Use this brief">
						<span class="t"><span class="icon-sm"><Icon /></span>{ex.title}</span>
						<p>{ex.brief}</p>
					</button>
				{/each}
			</div>

			{#if recent.length}
				<div class="section-h">
					<h3>Recent projects</h3>
					<span class="spacer"></span>
					<a class="btn ghost sm" href="/projects" data-tip="See every project">View all<span class="icon-sm"><ArrowRight /></span></a>
				</div>
				<div class="recent">
					{#each recent as r (r.project.id)}
						{@const sys = projects.system(r.project.designSystemId)}
						<a class="rcard" href="/studio/{r.project.id}" data-tip="Open in the Studio">
							<div class="thumb"><Thumb kind={r.project.kind} system={sys} /></div>
							<div>
								<b class="small truncate" style="display:block">{r.project.name}</b>
								<div class="xs subtle">{sys?.name ?? 'Custom'} · edited {ago(r.project.updatedAt)}</div>
							</div>
						</a>
					{/each}
				</div>
			{/if}
		</div>
	</div>
</main>

<PopMenu anchor={dsAnchor} width={280} onclose={() => (dsAnchor = null)}>
	<div class="menu-label">Design system</div>
	{#each projects.systems as s (s.id)}
		<button role="menuitemradio" aria-checked={ds?.id === s.id} onclick={() => pickDs(s.id)}>
			<span class="pal">
				<span style:background={s.swatches.bg}></span><span style:background={s.swatches.accent}></span><span
					style:background={s.swatches.text}
				></span>
			</span>
			{s.name}
			<span class="spacer"></span>
			{#if s.id === projects.defaultSystem}<span class="badge accent">Default</span>{/if}
		</button>
	{/each}
	<div class="sep"></div>
	<a href="/design-systems" data-tip="See every design system and its tokens"><Palette />Browse design systems</a>
</PopMenu>

<style>
	.home {
		max-width: 760px;
		margin: 0 auto;
		padding: 56px 32px 64px;
	}
	.hello {
		text-align: center;
		margin-bottom: 26px;
	}
	.hello h1 {
		font: 400 44px/1.1 var(--font-display);
		letter-spacing: -0.01em;
	}
	.hello p {
		margin-top: 8px;
		color: var(--text-2);
		font-size: 14px;
	}
	.composer {
		background: var(--surface);
		border: 1px solid var(--border-strong);
		border-radius: 18px;
		box-shadow: var(--shadow-md);
		position: relative;
	}
	.composer:focus-within {
		border-color: var(--accent);
		box-shadow:
			0 0 0 4px var(--accent-soft),
			var(--shadow-md);
	}
	.composer textarea {
		display: block;
		width: 100%;
		min-height: 96px;
		max-height: 260px;
		padding: 16px 18px 6px;
		border: 0;
		outline: none;
		resize: none;
		background: transparent;
		font-size: 15px;
		line-height: 1.55;
	}
	.types {
		display: flex;
		gap: 6px;
		padding: 4px 14px 10px;
		flex-wrap: wrap;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 10px 10px 12px;
		border-top: 1px solid var(--border);
	}
	.pick {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 9px;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--surface);
		color: var(--text-2);
		cursor: pointer;
		font-size: 12.5px;
		font-weight: 520;
	}
	.pick:hover {
		color: var(--text);
		border-color: var(--border-strong);
	}
	.pick .swatch {
		width: 14px;
		height: 14px;
		border-radius: 4px;
	}
	.go {
		height: 34px;
		padding: 0 14px;
		border-radius: 10px;
	}
	.hints {
		justify-content: center;
		margin-top: 10px;
		gap: 14px;
	}
	.lock {
		vertical-align: -2px;
		display: inline-flex;
	}
	.pal {
		display: flex;
	}
	.pal span {
		width: 10px;
		height: 18px;
	}
	.pal span:first-child {
		border-radius: 4px 0 0 4px;
		box-shadow: inset 1px 0 0 rgba(0, 0, 0, 0.12), inset 0 1px 0 rgba(0, 0, 0, 0.12), inset 0 -1px 0 rgba(0, 0, 0, 0.12);
	}
	.pal span:last-child {
		border-radius: 0 4px 4px 0;
	}
	.examples {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 10px;
		margin-top: 18px;
	}
	.ex {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 12px 14px;
		border-radius: 12px;
		border: 1px solid var(--border);
		background: var(--surface);
		cursor: pointer;
		text-align: left;
		transition:
			border-color 0.12s,
			transform 0.12s;
	}
	.ex:hover {
		border-color: var(--border-strong);
		transform: translateY(-1px);
	}
	.ex .t {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 11.5px;
		color: var(--text-3);
		font-weight: 600;
	}
	.ex p {
		font-size: 13px;
		color: var(--text);
	}
	.section-h {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 40px 0 12px;
	}
	.recent {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 14px;
	}
	.rcard {
		display: flex;
		flex-direction: column;
		gap: 8px;
		color: var(--text);
		min-width: 0;
	}
	.rcard .thumb {
		transition: box-shadow 0.12s;
	}
	.rcard:hover .thumb {
		box-shadow: var(--shadow-md);
	}
	.creating {
		position: absolute;
		inset: 0;
		border-radius: 18px;
		background: color-mix(in srgb, var(--surface) 88%, transparent);
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 10px;
		font-weight: 560;
		z-index: 5;
	}
	.spin {
		display: grid;
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (max-width: 900px) {
		.examples,
		.recent {
			grid-template-columns: 1fr 1fr;
		}
	}
	.using {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
		padding: 12px 14px 0;
	}
	.using .x {
		display: inline-grid;
		place-items: center;
		width: 16px;
		height: 16px;
		margin-left: 2px;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		cursor: pointer;
		opacity: 0.7;
	}
	.using .x:hover {
		opacity: 1;
	}
	.using .x :global(svg) {
		width: 12px;
		height: 12px;
	}
</style>
