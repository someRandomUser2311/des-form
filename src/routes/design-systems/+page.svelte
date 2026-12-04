<script module lang="ts">
	import { slugOf } from '#lib/design-systems/ds.ts';

	/** Give the rendered guide's h2/h3 ids so "On this page" can jump to them. */
	export function anchors(node: HTMLElement) {
		const apply = () => {
			for (const h of node.querySelectorAll('h2, h3')) h.id = `md-${slugOf(h.textContent ?? '')}`;
		};
		apply();
		const mo = new MutationObserver(apply);
		mo.observe(node, { childList: true });
		return { destroy: () => mo.disconnect() };
	}
</script>

<script lang="ts">
	/** Design systems (requirements PJ-4): browse, inspect, import, and create or revise one with the agent. */
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		ArrowLeft,
		Braces,
		Check,
		CircleAlert,
		CircleCheck,
		Copy,
		Ellipsis,
		FileText,
		Folder,
		FolderCode,
		FolderInput,
		FolderOpen,
		FolderSearch,
		Layers,
		LayoutDashboard,
		Palette,
		PenLine,
		Plus,
		Search,
		SearchX,
		Sparkles,
		Trash2
	} from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { filterSystems, outline, tokensJson, type DsFilter, type DsSort } from '#lib/design-systems/ds.ts';
	import Specimen from '#lib/design-systems/Specimen.svelte';
	import {
		checkDesignFolder,
		deleteDesignSystem,
		designDetail,
		draftDesignSystem,
		importDesignSystem,
		revealLibrary,
		type DesignDetail,
		type FolderCheck
	} from '#lib/ipc/library.ts';
	import { pickFolder, setDefaultDesignSystem, type DesignSystem } from '#lib/ipc/projects.ts';
	import { kindMeta } from '#lib/projects/meta.ts';
	import { projects } from '#lib/projects/store.svelte.ts';
	import { ago } from '#lib/settings/format.ts';
	import { renderMarkdown } from '#lib/studio/chat/markdown.ts';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { fileRows } from '#lib/library/library.ts';

	type Tab = 'overview' | 'md' | 'tokens' | 'files' | 'used';

	let filter = $state<DsFilter>('all');
	let sort = $state<DsSort>('name');
	let q = $state('');
	let menu = $state<{ ds: DesignSystem; anchor: DOMRect } | null>(null);

	const id = $derived(page.url.searchParams.get('id'));
	let detail = $state<DesignDetail | null>(null);
	let detailError = $state<string | null>(null);
	let tab = $state<Tab>('overview');
	let tokenView = $state<'css' | 'json'>('css');

	// Import
	let importOpen = $state(false);
	let picked = $state<{ path: string; check: FolderCheck } | null>(null);
	let importName = $state('');
	// Create / edit with the agent
	let createOpen = $state(false);
	let create = $state({ name: '', brief: '', source: 'brief' as 'brief' | 'folder', folder: '', baseId: '' });
	let editOpen = $state(false);
	let editBrief = $state('');
	let busy = $state(false);

	const list = $derived(filterSystems(projects.systems, filter, q, sort, projects.used));
	const counts = $derived({
		all: projects.systems.length,
		bundled: projects.systems.filter((d) => d.builtin).length,
		mine: projects.systems.filter((d) => !d.builtin).length
	});
	const sys = $derived(detail?.system ?? null);
	const md = $derived(detail ? renderMarkdown(detail.guide) : '');
	const toc = $derived(detail ? outline(detail.guide) : []);
	const words = $derived(detail ? detail.guide.split(/\s+/).filter(Boolean).length : 0);
	const assets = $derived(detail ? detail.files.filter((f) => f.path !== 'DESIGN.md' && f.path !== 'tokens.css' && f.path !== 'manifest.json') : []);

	onMount(() => {
		void projects.refresh();
	});

	$effect(() => {
		const want = id;
		detail = null;
		detailError = null;
		tab = 'overview';
		if (!want) return;
		designDetail(want)
			.then((d) => {
				if (id === want) detail = d;
			})
			.catch((e) => (detailError = (e as Error).message));
	});

	const openDetail = (d: DesignSystem) => goto(`/design-systems?id=${encodeURIComponent(d.id)}`);

	async function makeDefault(d: DesignSystem) {
		menu = null;
		try {
			await setDefaultDesignSystem(d.id);
			projects.defaultSystem = d.id;
			toasts.show(`${d.name} is the default for new designs`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function remove(d: DesignSystem) {
		menu = null;
		try {
			await deleteDesignSystem(d.id);
			toasts.show(`Moved “${d.name}” to the Trash`, 'success');
			await projects.reloadSystems();
			if (id === d.id) await goto('/design-systems');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	function startImport() {
		importOpen = true;
		picked = null;
		importName = '';
	}

	async function chooseImport() {
		const path = await pickFolder('Choose a design-system folder');
		if (!path) return;
		try {
			picked = { path, check: await checkDesignFolder(path) };
			importName = picked.check.name;
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function doImport() {
		if (!picked) return;
		busy = true;
		try {
			const ds = await importDesignSystem(picked.path, importName.trim());
			importOpen = false;
			await projects.reloadSystems();
			toasts.show(`Imported ${ds.name}`, 'success');
			await openDetail(ds);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	function startCreate(base: DesignSystem | null = null) {
		menu = null;
		create = { name: base ? `${base.name} copy` : '', brief: '', source: 'brief', folder: '', baseId: base?.id ?? '' };
		createOpen = true;
	}

	async function chooseReference() {
		const path = await pickFolder('Choose a codebase folder');
		if (path) create.folder = path;
	}

	async function doCreate() {
		busy = true;
		try {
			const info = await draftDesignSystem({
				name: create.name.trim(),
				brief: create.brief.trim(),
				baseId: create.baseId || null,
				editId: null,
				referenceDir: create.source === 'folder' ? create.folder || null : null
			});
			createOpen = false;
			projects.upsert(info);
			await goto(`/studio/${info.project.id}`);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	function startEdit() {
		if (detail?.draft) {
			void goto(`/studio/${detail.draft.id}`);
			return;
		}
		editBrief = '';
		editOpen = true;
	}

	async function doEdit() {
		if (!sys) return;
		busy = true;
		try {
			const info = await draftDesignSystem({
				name: sys.builtin ? `${sys.name} copy` : sys.name,
				brief: editBrief.trim(),
				baseId: null,
				editId: sys.id,
				referenceDir: null
			});
			editOpen = false;
			projects.upsert(info);
			await goto(`/studio/${info.project.id}`);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	function addChip(text: string) {
		editBrief = editBrief.trim() ? `${editBrief.trim()} ${text}.` : `${text}.`;
	}

	async function copy(text: string, what: string) {
		try {
			await navigator.clipboard.writeText(text);
			toasts.show(`Copied ${what}`, 'success');
		} catch {
			toasts.show("Couldn't copy", 'error');
		}
	}

	const canCreate = $derived(!!create.name.trim() && (create.source !== 'folder' || !!create.folder));
</script>

<PageFrame>
	{#snippet toolbar()}
		<button class="btn ghost sm" data-tip="Show your design-systems folder in Finder" onclick={() => revealLibrary('design-systems')}><FolderOpen />Design-systems folder</button>
	{/snippet}

	{#if id}
		{#if detailError}
			<div class="card"><EmptyState icon={Palette} title="Design system not found">{detailError}</EmptyState></div>
		{:else if detail && sys}
			<div class="detail-head">
				<button class="btn ghost icon" aria-label="Back to design systems" data-tip="Back" onclick={() => goto('/design-systems')}><ArrowLeft /></button>
				<div class="detail-logo" style:background={sys.swatches.bg} style:color={sys.swatches.text} style:font-family={sys.fonts.display}>Aa</div>
				<div class="grow min0">
					<div class="row">
						<h1>{sys.name}</h1>
						{#if projects.defaultSystem === sys.id}<span class="badge accent"><Check class="icon-sm" />Default</span>{/if}
						<span class="badge" class:accent={!sys.builtin}>{sys.builtin ? 'Bundled' : 'Mine'}</span>
						<span class="badge">{sys.mode === 'dark' ? 'Dark' : 'Light'}</span>
					</div>
					<div class="small muted desc">{sys.description}</div>
					{#if detail.folder}<div class="row small subtle"><Folder class="icon-sm" /><span class="mono">{detail.folder}</span></div>{/if}
				</div>
				{#if detail.folder}
					<button class="btn" onclick={() => revealLibrary('design-systems', sys.id)}><FolderSearch />Reveal folder</button>
				{/if}
				<button class="btn" onclick={startEdit}>
					<Sparkles />{detail.draft ? 'Open draft' : sys.builtin ? 'Duplicate and edit' : 'Edit with agent'}
				</button>
				<button class="btn primary" onclick={() => goto(`/?ds=${encodeURIComponent(sys.id)}`)}><Plus />Use for new design</button>
			</div>

			<div class="tabs detail-tabs" role="tablist">
				<button role="tab" aria-selected={tab === 'overview'} class:on={tab === 'overview'} onclick={() => (tab = 'overview')}><LayoutDashboard />Overview</button>
				<button role="tab" aria-selected={tab === 'md'} class:on={tab === 'md'} onclick={() => (tab = 'md')}><FileText />DESIGN.md</button>
				<button role="tab" aria-selected={tab === 'tokens'} class:on={tab === 'tokens'} onclick={() => (tab = 'tokens')}><Braces />Tokens</button>
				<button role="tab" aria-selected={tab === 'files'} class:on={tab === 'files'} onclick={() => (tab = 'files')}><Folder />Files</button>
				<button role="tab" aria-selected={tab === 'used'} class:on={tab === 'used'} onclick={() => (tab = 'used')}><Layers />Used by <span class="badge">{detail.usedBy.length}</span></button>
			</div>

			{#if tab === 'overview'}
				<Specimen tokens={detail.parsed} />
			{:else if tab === 'md'}
				<div class="row md-bar">
					<span class="badge success"><Check class="icon-sm" />Read by the agent on every run</span>
					<span class="subtle small">{words.toLocaleString()} words</span>
					<span class="spacer"></span>
					<button class="btn sm" onclick={() => copy(detail!.guide, 'DESIGN.md')}><Copy />Copy</button>
					<button class="btn sm" onclick={startEdit}><Sparkles />Revise with agent</button>
				</div>
				<div class="md-grid">
					<nav class="md-side small" aria-label="On this page">
						<span class="subtle xs side-label">ON THIS PAGE</span>
						{#each toc.filter((h) => h.level === 2) as h (h.slug)}
							<a href="#md-{h.slug}" onclick={(e) => (e.preventDefault(), document.getElementById(`md-${h.slug}`)?.scrollIntoView({ behavior: 'smooth' }))}>{h.text}</a>
						{/each}
					</nav>
					<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
					<article class="md-view card card-pad" data-testid="ds-md" use:anchors>{@html md}</article>
				</div>
			{:else if tab === 'tokens'}
				<div class="row md-bar">
					<span class="mono small muted">tokens.css</span><span class="subtle small">· {detail.parsed.length} custom properties</span>
					<span class="spacer"></span>
					<div class="seg sm" role="radiogroup" aria-label="Token format">
						<button class:on={tokenView === 'css'} role="radio" aria-checked={tokenView === 'css'} onclick={() => (tokenView = 'css')}>CSS</button>
						<button class:on={tokenView === 'json'} role="radio" aria-checked={tokenView === 'json'} onclick={() => (tokenView = 'json')}>JSON</button>
					</div>
					<button class="btn sm" onclick={() => copy(tokenView === 'css' ? detail!.tokens : tokensJson(detail!.parsed), 'tokens')}><Copy />Copy</button>
				</div>
				<pre class="code tokens" data-testid="ds-tokens">{tokenView === 'css' ? detail.tokens || '/* No tokens.css */' : tokensJson(detail.parsed)}</pre>
			{:else if tab === 'files'}
				<p class="subtle small files-note">Everything in the system's folder. Files in <span class="mono">assets/</span> are copied into projects that use it.</p>
				<div class="card list">
					{#each fileRows(detail.files) as f (f.label)}
						<div class="list-row small">
							{#if f.folder}<Folder class="icon-sm subtle" />{:else}<FileText class="icon-sm subtle" />{/if}
							<span class="mono grow">{f.label}</span><span class="xs subtle">{f.detail}</span>
						</div>
					{/each}
				</div>
				{#if !assets.length}<p class="xs subtle files-note">No assets.</p>{/if}
			{:else}
				<div class="card list">
					{#each detail.usedBy as p (p.id)}
						{@const K = kindMeta(p.kind).icon}
						<a class="list-row small" href="/studio/{p.id}"><K class="icon-sm subtle" /><span class="grow">{p.name}</span><span class="xs subtle">{kindMeta(p.kind).label} · edited {ago(p.updatedAt)}</span></a>
					{:else}
						<div class="list-row small muted">No projects use {sys.name} yet.</div>
					{/each}
				</div>
			{/if}
		{:else}
			<div class="loading small muted">Loading…</div>
		{/if}
	{:else}
		<PageHead title="Design systems">
			Every design reads the active system's <code>DESIGN.md</code> and tokens, so the agent stays on brand.
			{#snippet actions()}
				<button class="btn" onclick={startImport}><FolderInput />Import folder</button>
				<button class="btn primary" onclick={() => startCreate()}><Sparkles />Create with agent</button>
			{/snippet}
		</PageHead>

		<div class="toolbar">
			<div class="row" role="radiogroup" aria-label="Show">
				{#each [['all', 'All'], ['bundled', 'Bundled'], ['mine', 'Mine'], ['light', 'Light'], ['dark', 'Dark']] as [v, l] (v)}
					<button class="chip sm" class:on={filter === v} role="radio" aria-checked={filter === v} onclick={() => (filter = v as DsFilter)}>
						{l}{#if v === 'all' || v === 'bundled' || v === 'mine'}&nbsp;<span class="subtle">{counts[v as 'all' | 'bundled' | 'mine']}</span>{/if}
					</button>
				{/each}
			</div>
			<span class="spacer"></span>
			<div class="input-group search">
				<span class="addon"><Search class="icon-sm" /></span>
				<input class="input" bind:value={q} placeholder="Search design systems" aria-label="Search design systems" />
			</div>
			<select class="select sort" bind:value={sort} aria-label="Sort">
				<option value="name">Sort: Name</option>
				<option value="used">Sort: Most used</option>
			</select>
		</div>

		<div class="grid c3">
			{#each list as d (d.id)}
				{@const c = d.swatches}
				{@const used = projects.used[d.id] ?? 0}
				<div class="card ds-card" role="button" class:active-ds={projects.defaultSystem === d.id} data-ds={d.id} tabindex="0" aria-label={d.name} onclick={() => openDetail(d)} onkeydown={(e) => e.key === 'Enter' && openDetail(d)}>
					<div class="spec" style:background={c.bg} style:color={c.text}>
						<div class="spec-top">
							<div class="spec-aa" style:font-family={d.fonts.display}>Aa</div>
							<div class="spec-pal">{#each [c.bg, c.surface, c.text, c.accent, c.soft] as x, i (i)}<span style:background={x}></span>{/each}</div>
						</div>
						<div class="spec-bottom">
							<div class="spec-btn" style:background={c.accent} style:color={c.bg} style:border-radius="{Math.min(d.radius, 99)}px" style:font-family={d.fonts.body}>Get started</div>
							<div class="spec-mini" style:background={c.surface} style:border-radius="{Math.min(d.radius, 12)}px" style:font-family={d.fonts.body}>
								<b>Weekly report</b><span style:color={c.muted}>Revenue up 12% vs last week</span>
							</div>
						</div>
					</div>
					<div class="ds-meta">
						<div class="row">
							<h3 class="grow truncate">{d.name}</h3>
							{#if projects.defaultSystem === d.id}<span class="badge accent"><Check class="icon-sm" />Default</span>{/if}
							<button
								class="btn ghost icon sm"
								aria-label="More for {d.name}"
								aria-expanded={menu?.ds.id === d.id}
								onclick={(e) => (e.stopPropagation(), (menu = menu?.ds.id === d.id ? null : { ds: d, anchor: e.currentTarget.getBoundingClientRect() }))}
							><Ellipsis /></button>
						</div>
						<p class="small muted truncate">{d.description}</p>
						<div class="row">
							<span class="badge" class:accent={!d.builtin}>{d.builtin ? 'Bundled' : 'Mine'}</span>
							<span class="badge">{d.mode === 'dark' ? 'Dark' : 'Light'}</span>
							<span class="spacer"></span>
							<span class="xs subtle">{used ? `${used} project${used === 1 ? '' : 's'}` : 'Unused'}</span>
						</div>
					</div>
				</div>
			{/each}
		</div>
		{#if projects.loaded && !list.length}
			<EmptyState icon={SearchX} title="No design systems match">Try another filter, or create one from a brief.</EmptyState>
		{/if}
	{/if}
</PageFrame>

<PopMenu anchor={menu?.anchor ?? null} alignRight width={220} onclose={() => (menu = null)}>
	{#if menu}
		{@const d = menu.ds}
		<button role="menuitem" onclick={() => makeDefault(d)} disabled={projects.defaultSystem === d.id}><Check />Make default</button>
		<button role="menuitem" onclick={() => startCreate(d)}><Sparkles />Duplicate with agent</button>
		{#if !d.builtin}
			<button role="menuitem" onclick={() => ((menu = null), revealLibrary('design-systems', d.id))}><FolderSearch />Reveal folder</button>
			<div class="sep"></div>
			<button role="menuitem" class="danger" onclick={() => remove(d)}><Trash2 />Move to Trash</button>
		{/if}
	{/if}
</PopMenu>

<Modal open={importOpen} title="Import a design system" width={540} {busy} onclose={() => (importOpen = false)}>
	<p class="small muted sub">Any folder with a <code>DESIGN.md</code> works. Tokens and a manifest are optional.</p>
	<button class="drop" onclick={chooseImport}>
		<FolderInput /><span class="small"><b>Choose a folder</b></span><span class="xs subtle">It is copied into your design-systems folder</span>
	</button>
	{#if picked}
		<div class="row"><Folder /><b class="mono small">{picked.check.folder}/</b><span class="spacer"></span>
			{#if picked.check.ok}<span class="badge success">Ready to import</span>{:else}<span class="badge danger">No DESIGN.md</span>{/if}
		</div>
		<div class="card" data-testid="ds-check">
			{#each picked.check.rows as r (r.path)}
				<div class="list-row">
					{#if r.found}<CircleCheck class="ok" />{:else}<CircleAlert class={r.required ? 'bad' : 'warn'} />{/if}
					<span class="mono small grow">{r.path}</span><span class="xs subtle">{r.note}</span>
				</div>
			{/each}
		</div>
		<div class="field"><label class="label" for="ds-name">Display name</label><input id="ds-name" class="input" bind:value={importName} /></div>
	{/if}
	{#snippet foot()}
		<button class="btn" onclick={() => (importOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={doImport} disabled={busy || !picked?.check.ok}>Import</button>
	{/snippet}
</Modal>

<Modal open={createOpen} title="Create a design system" width={620} {busy} onclose={() => (createOpen = false)}>
	<p class="small muted sub">The agent writes DESIGN.md and tokens.css in a draft project, with a specimen page that shows the result as it works.</p>
	<div class="field"><label class="label" for="c-name">Name</label><input id="c-name" class="input" bind:value={create.name} placeholder="Harbor Health" /></div>
	<div class="field">
		<label class="label" for="c-brief">Brief</label>
		<textarea id="c-brief" class="textarea" rows="4" bind:value={create.brief} placeholder="Calm, trustworthy healthcare brand. Soft teal primary, warm off-white backgrounds, generous spacing. Must pass WCAG AA."></textarea>
		<span class="hint">Describe tone, colors, type and anything to avoid.</span>
	</div>
	<div class="field">
		<span class="label">Start from</span>
		<div class="opt-grid" role="radiogroup" aria-label="Start from">
			<button class="opt" class:on={create.source === 'brief'} role="radio" aria-checked={create.source === 'brief'} onclick={() => (create.source = 'brief')}>
				<PenLine /><b class="small">Brief only</b><span class="xs subtle">The agent proposes everything</span>
			</button>
			<button class="opt" class:on={create.source === 'folder'} role="radio" aria-checked={create.source === 'folder'} onclick={() => (create.source = 'folder')}>
				<FolderCode /><b class="small">Extract from folder</b><span class="xs subtle">Reads colors and type from a codebase's CSS</span>
			</button>
		</div>
		{#if create.source === 'folder'}
			<div class="row folder-pick">
				<button class="btn sm" onclick={chooseReference}><FolderOpen />Choose folder…</button>
				<span class="mono xs muted truncate">{create.folder || 'No folder chosen'}</span>
			</div>
		{/if}
	</div>
	<div class="field">
		<label class="label" for="c-base">Base on an existing system</label>
		<select id="c-base" class="select" bind:value={create.baseId}>
			<option value="">None</option>
			{#each projects.systems as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
		</select>
	</div>
	{#snippet foot()}
		<span class="subtle small foot-note">Opens as a draft project; save it to the library when you're happy.</span>
		<button class="btn" onclick={() => (createOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={doCreate} disabled={busy || !canCreate}><Sparkles />Create</button>
	{/snippet}
</Modal>

<Modal open={editOpen} title={sys?.builtin ? `Duplicate and edit ${sys?.name}` : `Edit ${sys?.name ?? ''} with agent`} width={560} {busy} onclose={() => (editOpen = false)}>
	<p class="small muted sub">
		{sys?.builtin
			? `Bundled systems stay as they are: the agent revises a copy, “${sys?.name} copy”, in a draft project.`
			: 'The agent revises DESIGN.md and tokens.css in a draft project. Saving it replaces this system.'}
	</p>
	<textarea class="textarea" rows="4" aria-label="What to change" bind:value={editBrief} placeholder="e.g. Make the accent slightly warmer, add a danger token, and tighten heading letter-spacing."></textarea>
	<div class="row chips">
		{#each ['Improve contrast', 'Add a dark variant', 'Add a components section'] as c (c)}
			<button class="chip sm" onclick={() => addChip(c)}>{c}</button>
		{/each}
	</div>
	{#snippet foot()}
		<button class="btn" onclick={() => (editOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={doEdit} disabled={busy}><Sparkles />Open draft</button>
	{/snippet}
</Modal>


<style>
	.toolbar {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 18px;
		flex-wrap: wrap;
	}
	.search {
		width: 260px;
	}
	.sort {
		width: 160px;
	}
	.ds-card {
		cursor: pointer;
		overflow: hidden;
		transition:
			border-color 0.12s,
			box-shadow 0.12s,
			transform 0.12s;
	}
	.ds-card:hover {
		border-color: var(--border-strong);
		box-shadow: var(--shadow-md);
		transform: translateY(-1px);
	}
	.ds-card.active-ds {
		outline: 2px solid var(--accent);
		outline-offset: -1px;
	}
	.spec {
		height: 168px;
		padding: 14px;
		display: flex;
		flex-direction: column;
		gap: 10px;
		border-bottom: 1px solid var(--border);
	}
	.spec-top {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
	}
	.spec-aa {
		font-size: 40px;
		line-height: 1;
		letter-spacing: -0.02em;
	}
	.spec-pal {
		display: flex;
		border-radius: 6px;
		overflow: hidden;
		box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.08);
	}
	.spec-pal span {
		width: 16px;
		height: 34px;
	}
	.spec-bottom {
		margin-top: auto;
		display: flex;
		align-items: flex-end;
		gap: 10px;
	}
	.spec-btn {
		font-size: 11px;
		font-weight: 600;
		padding: 7px 12px;
		white-space: nowrap;
	}
	.spec-mini {
		flex: 1;
		padding: 8px 10px;
		font-size: 10px;
		line-height: 1.35;
		min-width: 0;
		border: 1px solid rgba(127, 127, 127, 0.25);
	}
	.spec-mini b {
		display: block;
		font-size: 11px;
		margin-bottom: 2px;
	}
	.ds-meta {
		padding: 12px 14px 14px;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.ds-meta .row {
		gap: 6px;
	}
	.detail-head {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 14px 0 18px;
	}
	.detail-head h1 {
		margin: 0;
	}
	.desc {
		margin: 2px 0 4px;
	}
	.min0 {
		min-width: 0;
	}
	.detail-logo {
		width: 56px;
		height: 56px;
		border-radius: 14px;
		display: grid;
		place-items: center;
		font-size: 26px;
		box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.08);
		flex: none;
	}
	.detail-tabs {
		padding: 0;
		margin-bottom: 20px;
	}
	.detail-tabs button :global(svg) {
		width: 15px;
		height: 15px;
	}
	.md-bar {
		margin-bottom: 14px;
	}
	.md-grid {
		display: grid;
		grid-template-columns: 180px 1fr;
		gap: 32px;
		align-items: start;
	}
	.md-side {
		position: sticky;
		top: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.side-label {
		padding: 4px 8px;
		font-weight: 600;
	}
	.md-side a {
		color: var(--text-2);
		padding: 4px 8px;
		border-radius: 5px;
		font-size: 12.5px;
	}
	.md-side a:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.md-view {
		max-width: 760px;
		font-size: 14px;
		line-height: 1.65;
		padding: 28px 32px;
	}
	.md-view :global(h1) {
		font-size: 26px;
		margin: 0 0 6px;
	}
	.md-view :global(h2) {
		font-size: 17px;
		margin: 26px 0 8px;
		padding-bottom: 6px;
		border-bottom: 1px solid var(--border);
	}
	.md-view :global(h3) {
		font-size: 14px;
		margin: 18px 0 6px;
	}
	.md-view :global(p),
	.md-view :global(ul),
	.md-view :global(ol) {
		margin: 0 0 10px;
		color: var(--text-2);
	}
	.md-view :global(ul),
	.md-view :global(ol) {
		padding-left: 20px;
	}
	.md-view :global(code) {
		background: var(--surface-2);
		padding: 1px 5px;
		border-radius: 4px;
		color: var(--text);
		font-size: 12.5px;
	}
	.md-view :global(table) {
		border-collapse: collapse;
		margin: 6px 0 14px;
		font-size: 13px;
	}
	.md-view :global(th),
	.md-view :global(td) {
		border: 1px solid var(--border);
		padding: 5px 10px;
		text-align: left;
	}
	.tokens {
		max-height: 560px;
		overflow: auto;
		margin: 0;
	}
	.files-note {
		margin: 0 0 10px;
	}
	.list {
		overflow: hidden;
	}
	.list-row {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 9px 12px;
		border-bottom: 1px solid var(--border);
		color: inherit;
	}
	.list-row:last-child {
		border-bottom: 0;
	}
	a.list-row:hover {
		background: var(--surface-2);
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
	.loading {
		padding: 40px;
		text-align: center;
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
	.opt-grid {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 8px;
	}
	.opt {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 4px;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		cursor: pointer;
		background: var(--surface);
		font: inherit;
		color: inherit;
		text-align: left;
	}
	.opt :global(svg) {
		width: 16px;
		height: 16px;
	}
	.opt:hover {
		border-color: var(--border-strong);
	}
	.opt.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.folder-pick {
		margin-top: 8px;
		gap: 10px;
	}
	.foot-note {
		margin-right: auto;
	}
	.chips {
		gap: 6px;
		flex-wrap: wrap;
	}
</style>
