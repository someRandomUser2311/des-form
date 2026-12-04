<script lang="ts">
	/** Skills, templates and craft guides (requirements PJ-5). */
	import { goto } from '$app/navigation';
	import {
		BookOpen,
		CornerDownRight,
		Eye,
		FileText,
		Folder,
		FolderInput,
		FolderOpen,
		FolderPlus,
		Info,
		LayoutTemplate,
		PenLine,
		Plus,
		Ruler,
		Search,
		SearchX,
		Sparkles,
		Trash2,
		WandSparkles,
		X,
		CircleCheck,
		CircleAlert
	} from '@lucide/svelte';
	import { onMount } from 'svelte';
	import {
		checkSkillFolder,
		craftText,
		deleteSkill,
		importSkill,
		libraryList,
		revealLibrary,
		setCraft,
		setProjectSkill,
		skillDetail,
		templateDetail,
		writeSkill,
		type FolderCheck,
		type LibraryItem,
		type LibraryList,
		type Skill,
		type Template
	} from '#lib/ipc/library.ts';
	import { pickFolder } from '#lib/ipc/projects.ts';
	import { iconFor } from '#lib/library/icons.ts';
	import { CATEGORIES, craftTotals, fileRows, filterSkills, filterTemplates, kTokens, tintOf } from '#lib/library/library.ts';
	import Sketch from '#lib/library/Sketch.svelte';
	import { recentProjects } from '#lib/projects/meta.ts';
	import { projects } from '#lib/projects/store.svelte.ts';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	type Tab = 'skills' | 'templates' | 'craft';

	let lib = $state<LibraryList | null>(null);
	let error = $state<string | null>(null);
	let tab = $state<Tab>('skills');
	let category = $state<string>('All');
	let q = $state('');

	/** The open drawer: a skill or template and its files. */
	let open = $state<{ kind: 'skill'; item: Skill; detail: LibraryItem | null } | { kind: 'template'; item: Template; detail: LibraryItem | null } | null>(null);

	let addOpen = $state(false);
	let addMode = $state<'import' | 'write'>('import');
	let picked = $state<{ path: string; check: FolderCheck } | null>(null);
	let draft = $state({ name: '', category: 'Landing page', when: '', body: '' });
	let busy = $state(false);

	let craftView = $state<{ name: string; text: string } | null>(null);

	const skills = $derived(lib ? filterSkills(lib.skills, category, q) : []);
	const templates = $derived(lib ? filterTemplates(lib.templates, category, q) : []);
	const totals = $derived(lib ? craftTotals(lib.craft) : { on: 0, tokens: 0 });
	const shown = $derived(tab === 'skills' ? skills.length : tab === 'templates' ? templates.length : 1);
	/** "Add to current project": the project opened last. */
	const current = $derived(recentProjects(projects.items, 1)[0] ?? null);

	async function load() {
		try {
			lib = await libraryList();
			error = null;
		} catch (e) {
			error = (e as Error).message;
		}
	}

	onMount(() => {
		void load();
		void projects.refresh();
	});

	async function openSkill(s: Skill) {
		open = { kind: 'skill', item: s, detail: null };
		try {
			const detail = await skillDetail(s.id);
			if (open?.item.id === s.id) open.detail = detail;
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function openTemplate(t: Template) {
		open = { kind: 'template', item: t, detail: null };
		try {
			const detail = await templateDetail(t.id);
			if (open?.item.id === t.id) open.detail = detail;
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	const useSkill = (id: string) => goto(`/?skill=${encodeURIComponent(id)}`);
	const useTemplate = (id: string) => goto(`/?template=${encodeURIComponent(id)}`);

	async function addToCurrent(s: Skill) {
		if (!current) return;
		try {
			await setProjectSkill(current.project.id, s.id);
			toasts.show(`Added to “${current.project.name}”`, 'success');
			open = null;
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function removeSkill(s: Skill) {
		try {
			await deleteSkill(s.id);
			toasts.show(`Moved “${s.name}” to the Trash`, 'success');
			open = null;
			await load();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function toggleCraft(id: string, on: boolean) {
		if (!lib) return;
		const item = lib.craft.find((c) => c.guide.id === id);
		if (item) item.enabled = on;
		await saveCraft();
	}

	async function enableAll() {
		if (!lib) return;
		for (const c of lib.craft) c.enabled = true;
		await saveCraft();
	}

	async function saveCraft() {
		if (!lib) return;
		try {
			await setCraft(lib.craft.filter((c) => c.enabled).map((c) => c.guide.id));
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function viewCraft(id: string, name: string) {
		try {
			craftView = { name, text: await craftText(id) };
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	function startAdd() {
		addOpen = true;
		addMode = 'import';
		picked = null;
		draft = { name: '', category: 'Landing page', when: '', body: '' };
	}

	async function chooseFolder() {
		const path = await pickFolder('Choose a skill folder');
		if (!path) return;
		try {
			picked = { path, check: await checkSkillFolder(path) };
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function add() {
		busy = true;
		try {
			const s =
				addMode === 'import'
					? await importSkill(picked!.path)
					: await writeSkill({ name: draft.name.trim(), category: draft.category, when: draft.when.trim(), body: draft.body });
			addOpen = false;
			toasts.show(`Added “${s.name}” to your library`, 'success');
			await load();
			tab = 'skills';
			category = 'All';
			q = '';
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	const canAdd = $derived(addMode === 'import' ? !!picked?.check.ok : !!draft.name.trim() && !!draft.body.trim());

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && open && !addOpen && !craftView) open = null;
	}
</script>

<svelte:window onkeydown={onKey} />

<PageFrame>
	{#snippet toolbar()}
		{#if lib}
			<button class="btn ghost sm" data-tip="Show the library folder in Finder" onclick={() => revealLibrary('skills')}><FolderOpen />{lib.folder}</button>
		{/if}
	{/snippet}
	<PageHead title="Skills & templates">
		Skills tell the agent <i>how</i> to work. Templates give it a starting layout. Both are plain folders you can read and edit.
		{#snippet actions()}
			<button class="btn" onclick={startAdd}><Plus />Add skill</button>
		{/snippet}
	</PageHead>

	{#if error}
		<div class="card">
			<EmptyState icon={BookOpen} title="The library isn't available">{error}</EmptyState>
		</div>
	{:else if lib}
		<div class="tabs lib-tabs" role="tablist">
			<button role="tab" aria-selected={tab === 'skills'} class:on={tab === 'skills'} onclick={() => (tab = 'skills')}><WandSparkles />Skills <span class="badge" data-testid="n-skills">{lib.skills.length}</span></button>
			<button role="tab" aria-selected={tab === 'templates'} class:on={tab === 'templates'} onclick={() => (tab = 'templates')}><LayoutTemplate />Templates <span class="badge" data-testid="n-templates">{lib.templates.length}</span></button>
			<button role="tab" aria-selected={tab === 'craft'} class:on={tab === 'craft'} onclick={() => (tab = 'craft')}><Ruler />Craft guides <span class="badge">{lib.craft.length}</span></button>
		</div>

		{#if tab !== 'craft'}
			<div class="toolbar">
				<div class="row cats" role="radiogroup" aria-label="Category">
					{#each CATEGORIES as c (c)}
						<button class="chip sm" class:on={category === c} role="radio" aria-checked={category === c} onclick={() => (category = c)}>{c}</button>
					{/each}
				</div>
				<span class="spacer"></span>
				<div class="input-group search">
					<span class="addon"><Search class="icon-sm" /></span>
					<input class="input" bind:value={q} placeholder="Search skills and templates" aria-label="Search skills and templates" />
				</div>
			</div>
		{/if}

		{#if tab === 'skills'}
			<div class="grid c3">
				{#each skills as s (s.id)}
					{@const [bg, fg] = tintOf(s.category)}
					{@const Icon = iconFor(s.icon)}
					<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
					<article class="card item" data-skill={s.id} onclick={() => openSkill(s)}>
						<div class="item-body">
							<div class="row">
								<div class="item-icon" style:background={bg} style:color={fg}><Icon /></div>
								<div class="grow"><h3 class="truncate">{s.name}</h3><div class="xs subtle">{s.category}</div></div>
							</div>
							<p class="small muted">{s.description}</p>
							<div class="tags">
								<span class="badge" class:accent={!s.builtin}>{s.builtin ? 'Bundled' : 'Mine'}</span>
								{#if s.vision}<span class="badge warning">Needs vision</span>{/if}
							</div>
						</div>
						<div class="item-foot">
							<button class="btn ghost sm" onclick={(e) => (e.stopPropagation(), openSkill(s))}><Eye />Preview</button>
							<span class="spacer"></span>
							<button class="btn sm" onclick={(e) => (e.stopPropagation(), useSkill(s.id))}><Sparkles />Use</button>
						</div>
					</article>
				{/each}
			</div>
		{:else if tab === 'templates'}
			<div class="grid c3">
				{#each templates as t (t.id)}
					<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
					<article class="card item" data-template={t.id} onclick={() => openTemplate(t)}>
						<div class="thumb"><Sketch kind={t.sketch} /></div>
						<div class="item-body">
							<div class="row"><h3 class="grow truncate">{t.name}</h3><span class="badge">{t.category}</span></div>
							<p class="small muted">{t.description}</p>
						</div>
						<div class="item-foot">
							<button class="btn ghost sm" onclick={(e) => (e.stopPropagation(), openTemplate(t))}><Eye />Preview</button>
							<span class="spacer"></span>
							<button class="btn sm" onclick={(e) => (e.stopPropagation(), useTemplate(t.id))}><Sparkles />Use</button>
						</div>
					</article>
				{/each}
			</div>
		{:else}
			<div class="callout info craft-note">
				<Info />
				<div class="grow small">
					<b>Craft guides are short rulebooks added to the agent's instructions.</b>
					<div class="muted">They apply to every project. Each enabled guide adds its size in tokens to every run.</div>
				</div>
			</div>
			<div class="row craft-sum">
				<span class="small"><b data-testid="craft-on">{totals.on}</b> of {lib.craft.length} enabled</span>
				<span class="subtle small">· ~<span data-testid="craft-tokens">{kTokens(totals.tokens)}</span> tokens per run</span>
				<span class="spacer"></span>
				<button class="btn sm ghost" onclick={enableAll}>Enable all</button>
			</div>
			<div class="card">
				{#each lib.craft as c (c.guide.id)}
					{@const Icon = iconFor(c.guide.icon)}
					<div class="craft-row" data-craft={c.guide.id}>
						<div class="craft-icon"><Icon /></div>
						<div class="grow"><div class="craft-name">{c.guide.name}</div><div class="small muted">{c.guide.description}</div></div>
						<span class="xs subtle mono tok">~{c.guide.tokens} tok</span>
						<button class="btn ghost sm" onclick={() => viewCraft(c.guide.id, c.guide.name)}><FileText />View</button>
						<label class="row small toggle">
							<span class="muted">Include in agent prompt</span>
							<label class="switch"><input type="checkbox" aria-label="Include {c.guide.name}" checked={c.enabled} onchange={(e) => toggleCraft(c.guide.id, e.currentTarget.checked)} /><span></span></label>
						</label>
					</div>
				{/each}
			</div>
		{/if}

		{#if shown === 0}
			<EmptyState icon={SearchX} title="Nothing matches">Try a different category or search term.</EmptyState>
		{/if}
	{/if}
</PageFrame>

<!-- Detail drawer -->
<aside class="drawer" class:open={!!open} aria-hidden={!open} aria-label="Details" data-testid="lib-drawer">
	{#if open}
		{@const x = open.item}
		{@const [bg, fg] = tintOf(x.category)}
		{@const Icon = open.kind === 'skill' ? iconFor(open.item.icon) : LayoutTemplate}
		<div class="drawer-head">
			<div class="item-icon" style:background={bg} style:color={fg}><Icon /></div>
			<div class="grow">
				<h2>{x.name}</h2>
				<div class="row small muted">
					<span>{open.kind === 'skill' ? 'Skill' : 'Template'}</span><span class="subtle">·</span><span>{x.category}</span><span class="subtle">·</span>
					<span class="badge" class:accent={!x.builtin}>{x.builtin ? 'Bundled' : 'Mine'}</span>
				</div>
			</div>
			<button class="btn ghost icon" aria-label="Close" onclick={() => (open = null)}><X /></button>
		</div>
		<div class="drawer-body">
			<div class="dsec">
				<h4>What it does</h4>
				<p class="muted lh">
					{x.description}
					{open.kind === 'skill'
						? ' The agent follows these instructions together with the active design system and enabled craft guides.'
						: ' The agent starts from this layout, restyled with the active design system.'}
				</p>
			</div>
			<div class="dsec">
				<h4>Example output</h4>
				<div class="thumb-wrap"><div class="thumb"><Sketch kind={open.item.sketch} /></div></div>
			</div>
			{#if open.kind === 'skill'}
				<div class="dsec">
					<h4>Asks you for</h4>
					<div class="input-list small">
						{#each open.item.inputs.length ? open.item.inputs : ['What the page is for', 'Real copy, or let the agent draft it'] as i (i)}
							<div><CornerDownRight class="icon-sm subtle" /><span>{i}</span></div>
						{/each}
					</div>
				</div>
				<div class="dsec">
					<h4>Works with</h4>
					<div class="tags">{#each open.item.types as t (t)}<span class="chip sm on">{t}</span>{/each}</div>
				</div>
			{/if}
			<div class="dsec">
				<div class="row file-head">
					<h4>{open.kind === 'skill' ? 'SKILL.md' : 'TEMPLATE.md'}</h4>
					<span class="spacer"></span>
					{#if open.detail?.folder}
						<button class="btn ghost sm" onclick={() => revealLibrary('skills', x.id)}><Folder />Reveal folder</button>
					{/if}
				</div>
				<pre class="code doc" data-testid="lib-doc">{open.detail?.doc ?? '…'}</pre>
			</div>
			<div class="dsec">
				<h4>Files</h4>
				{#each fileRows(open.detail?.files ?? []) as f (f.label)}
					<div class="file-row small">
						{#if f.folder}<Folder class="icon-sm subtle" />{:else}<FileText class="icon-sm subtle" />{/if}
						<span class="mono grow">{f.label}</span><span class="xs subtle">{f.detail}</span>
					</div>
				{/each}
			</div>
		</div>
		<div class="drawer-foot">
			{#if open.kind === 'skill'}
				{@const s = open.item}
				{#if current}
					<button class="btn" onclick={() => addToCurrent(s)} data-tip="The agent follows it on every run in that project"><FolderPlus />Add to “{current.project.name}”</button>
				{/if}
				{#if !s.builtin}
					<button class="btn ghost icon" aria-label="Delete skill" data-tip="Move to Trash" onclick={() => removeSkill(s)}><Trash2 /></button>
				{/if}
				<span class="spacer"></span>
				<button class="btn primary" onclick={() => useSkill(s.id)}><Sparkles />Use in new design</button>
			{:else}
				{@const t = open.item}
				<span class="spacer"></span>
				<button class="btn primary" onclick={() => useTemplate(t.id)}><Sparkles />Use in new design</button>
			{/if}
		</div>
	{/if}
</aside>

<Modal open={addOpen} title="Add a skill" width={600} {busy} onclose={() => (addOpen = false)}>
	<p class="small muted sub">A skill is a folder with a <code>SKILL.md</code> file, plus optional references and assets.</p>
	<div class="seg" role="radiogroup" aria-label="How to add">
		<button class:on={addMode === 'import'} role="radio" aria-checked={addMode === 'import'} onclick={() => (addMode = 'import')}><FolderInput />Import folder</button>
		<button class:on={addMode === 'write'} role="radio" aria-checked={addMode === 'write'} onclick={() => (addMode = 'write')}><PenLine />Write new</button>
	</div>
	{#if addMode === 'import'}
		<button class="drop" onclick={chooseFolder}>
			<FolderInput />
			<span class="small"><b>Choose a skill folder</b></span>
			<span class="xs subtle">It is copied into your library</span>
		</button>
		{#if picked}
			<div class="card" data-testid="skill-check">
				<div class="list-row"><Folder /><b class="mono small grow">{picked.check.folder}/</b>
					{#if picked.check.ok}<span class="badge success">Ready to import</span>{:else}<span class="badge danger">No SKILL.md</span>{/if}
				</div>
				{#each picked.check.rows as r (r.path)}
					<div class="list-row">
						{#if r.found}<CircleCheck class="ok" />{:else}<CircleAlert class={r.required ? 'bad' : 'warn'} />{/if}
						<span class="mono small grow">{r.path}</span><span class="xs subtle">{r.note}</span>
					</div>
				{/each}
			</div>
		{/if}
	{:else}
		<div class="grid c2 g12">
			<div class="field"><label class="label" for="sk-name">Name</label><input id="sk-name" class="input" bind:value={draft.name} placeholder="Release notes page" /></div>
			<div class="field">
				<label class="label" for="sk-cat">Category</label>
				<select id="sk-cat" class="select" bind:value={draft.category}>
					{#each CATEGORIES.slice(1) as c (c)}<option>{c}</option>{/each}
				</select>
			</div>
		</div>
		<div class="field"><label class="label" for="sk-when">When should the agent use it?</label><input id="sk-when" class="input" bind:value={draft.when} placeholder="When the brief asks for a changelog or release notes page." /></div>
		<div class="field">
			<label class="label" for="sk-body">Instructions</label>
			<textarea id="sk-body" class="textarea mono" rows="8" bind:value={draft.body} placeholder="# Release notes page&#10;1. Group entries by version, newest first.&#10;2. Each entry: tag, one-line title, short body."></textarea>
			<span class="hint">Markdown. Keep it focused — the agent reads this on every run that uses the skill.</span>
		</div>
	{/if}
	{#snippet foot()}
		<button class="btn" onclick={() => (addOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={add} disabled={busy || !canAdd}>Add skill</button>
	{/snippet}
</Modal>

<Modal open={!!craftView} title={craftView?.name ?? ''} width={620} onclose={() => (craftView = null)}>
	<pre class="code doc tall">{craftView?.text}</pre>
</Modal>

<style>
	.lib-tabs {
		padding: 0;
		margin-bottom: 16px;
	}
	.lib-tabs button :global(svg) {
		width: 15px;
		height: 15px;
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 18px;
		flex-wrap: wrap;
	}
	.cats {
		flex-wrap: wrap;
		gap: 6px;
	}
	.search {
		width: 240px;
	}
	.item {
		cursor: pointer;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		transition:
			border-color 0.12s,
			box-shadow 0.12s,
			transform 0.12s;
	}
	.item:hover {
		border-color: var(--border-strong);
		box-shadow: var(--shadow-md);
		transform: translateY(-1px);
	}
	.item-body {
		padding: 14px;
		display: flex;
		flex-direction: column;
		gap: 8px;
		flex: 1;
	}
	.item-foot {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 10px 14px;
		border-top: 1px solid var(--border);
	}
	.item-icon {
		width: 36px;
		height: 36px;
		border-radius: 10px;
		display: grid;
		place-items: center;
		flex: none;
	}
	.item-icon :global(svg) {
		width: 18px;
		height: 18px;
	}
	.item p {
		display: -webkit-box;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		min-height: 38px;
	}
	.tags {
		display: flex;
		gap: 5px;
		flex-wrap: wrap;
	}
	.item .thumb {
		border-radius: 0;
		border: 0;
		border-bottom: 1px solid var(--border);
	}
	.thumb-wrap {
		padding: 14px;
		background: var(--canvas);
		border-radius: var(--r-md);
	}
	.thumb-wrap .thumb {
		box-shadow: var(--shadow-sm);
	}
	.drawer-head {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 16px 18px;
		border-bottom: 1px solid var(--border);
	}
	.drawer-body {
		flex: 1;
		overflow: auto;
		padding: 18px;
		display: flex;
		flex-direction: column;
		gap: 20px;
	}
	.drawer-foot {
		display: flex;
		gap: 8px;
		padding: 14px 18px;
		border-top: 1px solid var(--border);
	}
	.dsec h4 {
		font-size: 11.5px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-3);
		margin-bottom: 8px;
	}
	.file-head {
		margin-bottom: 8px;
	}
	.file-head h4 {
		margin: 0;
	}
	.lh {
		line-height: 1.6;
	}
	.input-list {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.input-list div {
		display: flex;
		gap: 8px;
		align-items: flex-start;
	}
	.file-row {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 6px 0;
		border-bottom: 1px solid var(--border);
	}
	.file-row:last-child {
		border-bottom: 0;
	}
	.doc {
		max-height: 260px;
		overflow: auto;
		white-space: pre-wrap;
		margin: 0;
	}
	.doc.tall {
		max-height: 60vh;
	}
	.craft-note {
		margin-bottom: 14px;
	}
	.craft-sum {
		margin-bottom: 10px;
	}
	.craft-row {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--border);
	}
	.craft-row:last-child {
		border-bottom: 0;
	}
	.craft-name {
		font-weight: 560;
	}
	.craft-icon {
		width: 34px;
		height: 34px;
		border-radius: 9px;
		background: var(--surface-2);
		display: grid;
		place-items: center;
		flex: none;
		color: var(--text-2);
	}
	.craft-icon :global(svg) {
		width: 17px;
		height: 17px;
	}
	.tok {
		width: 70px;
		text-align: right;
	}
	.toggle {
		gap: 8px;
		width: 190px;
		justify-content: flex-end;
	}
	.sub {
		margin-top: -8px;
	}
	.drop {
		border: 1.5px dashed var(--border-strong);
		border-radius: var(--r-lg);
		padding: 22px;
		text-align: center;
		color: var(--text-2);
		background: var(--surface-2);
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		cursor: pointer;
		width: 100%;
		font: inherit;
	}
	.drop:hover {
		border-color: var(--accent);
		color: var(--text);
	}
	.list-row {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 9px 12px;
		border-bottom: 1px solid var(--border);
	}
	.list-row:last-child {
		border-bottom: 0;
	}
	.list-row :global(svg) {
		width: 16px;
		height: 16px;
	}
	.list-row :global(.ok) {
		color: var(--success);
	}
	.list-row :global(.warn) {
		color: var(--warning);
	}
	.list-row :global(.bad) {
		color: var(--danger);
	}
	.g12 {
		gap: 12px;
	}
</style>
