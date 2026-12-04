<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		ArrowLeft,
		ChevronsLeftRight,
		Columns2,
		Download,
		FileCode,
		FileDiff as FileDiffIcon,
		Flag,
		History,
		Info,
		LoaderCircle,
		MousePointerClick,
		Pencil,
		Play,
		RotateCcw,
		Sparkles,
		Split,
		StickyNote,
		X,
		Plus,
		ExternalLink
	} from '@lucide/svelte';
	import Modal from '#lib/ui/Modal.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { getProject, pickSavePath } from '#lib/ipc/projects.ts';
	import { previewApi } from '#lib/ipc/preview.ts';
	import {
		createCheckpoint,
		exportRevision,
		listRevisions,
		restoreRevision,
		revisionBrief,
		revisionDiff,
		revisionMarks,
		type ElementDiff,
		type FileDiff,
		type Revision,
		type RevisionBrief,
		type RevisionExport
	} from '#lib/ipc/history.ts';
	import { byDay, comparePair, fileChips, kindOf, KIND_LABEL, matchesFilter, summaryOf, timeLabel, dayLabel, touchesMotion, type CompareBase, type RevFilter, type RevKind } from '#lib/history/history.ts';
	import RevisionFrame from '#lib/history/RevisionFrame.svelte';

	type View = 'sbs' | 'overlay' | 'code';

	const id = $derived(page.params.id ?? '');
	let name = $state('');
	let entry = $state('index.html');
	let origin = $state('');
	let revs = $state<Revision[]>([]);
	let head = $state<string | null>(null);
	let loadError = $state<string | null>(null);
	let loaded = $state(false);

	let selId = $state<string | null>(null);
	let filter = $state<RevFilter>('all');
	let base = $state<CompareBase>('prev');
	let view = $state<View>('sbs');
	let split = $state(50);
	let replayKey = $state(0);

	let brief = $state<RevisionBrief | null>(null);
	let diffs = $state<FileDiff[] | null>(null);
	let marks = $state<ElementDiff | null>(null);
	let diffError = $state<string | null>(null);

	let restoreOpen = $state(false);
	let restoreCheckpoint = $state(true);
	let checkpointOpen = $state(false);
	let cpName = $state('');
	let cpNote = $state('');
	let exportOpen = $state(false);
	let exportFormat = $state<RevisionExport>('html');
	let busy = $state(false);

	const ICONS: Record<RevKind, typeof Sparkles> = { agent: Sparkles, manual: Pencil, checkpoint: Flag, restore: RotateCcw, start: Plus, external: FileCode };
	const BADGE: Record<RevKind, string> = { agent: 'accent', manual: '', checkpoint: '', restore: 'warning', start: '', external: '' };

	const sel = $derived(revs.find((r) => r.id === selId) ?? null);
	const shown = $derived(revs.filter((r) => matchesFilter(r, filter)));
	const groups = $derived(byDay(shown));
	const checkpoints = $derived(revs.filter((r) => r.checkpoint));
	const pair = $derived(selId ? comparePair(revs, selId, base, head) : null);
	const isHead = $derived(!!sel && sel.id === head);
	const motionChanged = $derived(touchesMotion(diffs?.map((d) => d.path) ?? []) || (!!pair?.after && touchesMotion(pair.after.paths)));

	async function load(selectId?: string) {
		try {
			const [p, list, o] = await Promise.all([getProject(id), listRevisions(id), origin ? Promise.resolve(origin) : previewApi().origin()]);
			name = p.project.name;
			entry = p.project.entry || 'index.html';
			origin = o;
			revs = list.revisions;
			head = list.head;
			if (selectId) selId = selectId;
			else if (!selId || !revs.some((r) => r.id === selId)) selId = head ?? revs[0]?.id ?? null;
			loadError = null;
		} catch (e) {
			loadError = (e as Error).message;
		} finally {
			loaded = true;
		}
	}

	$effect(() => {
		if (id) void load();
	});

	// What made the selected revision.
	$effect(() => {
		const r = sel;
		brief = null;
		if (!r?.runId) return;
		const want = r.id;
		revisionBrief(id, r.id).then(
			(b) => {
				if (selId === want) brief = b;
			},
			() => {}
		);
	});

	// Diffs and changed elements for the pair being compared.
	$effect(() => {
		const p = pair;
		const v = view;
		diffs = null;
		marks = null;
		diffError = null;
		if (!p) return;
		const key = `${p.before?.id}:${p.after.id}`;
		const current = () => `${pair?.before?.id}:${pair?.after.id}` === key;
		revisionDiff(id, p.before?.id ?? null, p.after.id).then(
			(d) => current() && (diffs = d),
			(e) => current() && (diffError = (e as Error).message)
		);
		if (p.before && v !== 'code') {
			revisionMarks(id, p.before.id, p.after.id, entry).then(
				(m) => current() && (marks = m),
				() => {}
			);
		}
	});

	function select(r: Revision) {
		selId = r.id;
	}

	function onTimelineKey(e: KeyboardEvent) {
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
		const i = shown.findIndex((r) => r.id === selId);
		const next = shown[e.key === 'ArrowDown' ? i + 1 : i - 1];
		if (!next) return;
		e.preventDefault();
		selId = next.id;
		queueMicrotask(() => document.querySelector<HTMLElement>(`.rev[data-rev="${next.id}"]`)?.focus());
	}

	const revTag = (r: Revision) => `r${r.seq}`;
	const short = (s: string, n = 34) => (s.length > n ? s.slice(0, n - 2) + '…' : s);

	// ------------------------------------------------------------ actions

	function openCheckpoint() {
		cpName = sel?.checkpoint ?? '';
		cpNote = sel?.note ?? '';
		checkpointOpen = true;
	}

	async function saveCheckpoint() {
		if (!sel || !cpName.trim()) return;
		busy = true;
		try {
			const r = await createCheckpoint(id, isHead ? null : sel.id, cpName, cpNote || null);
			checkpointOpen = false;
			await load(r.id);
			toasts.show(`Checkpoint “${r.checkpoint}” created`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	async function doRestore() {
		if (!sel) return;
		busy = true;
		const tag = revTag(sel);
		try {
			const out = await restoreRevision(id, sel.id, restoreCheckpoint);
			restoreOpen = false;
			await load(out.history.head?.id ?? undefined);
			toasts.show(out.changed.length ? `Restored ${tag} as a new revision` : `${tag} matches the current version: nothing to restore`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	async function doExport() {
		if (!sel) return;
		const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'project';
		const ext = exportFormat === 'html' ? 'html' : 'zip';
		const path = await pickSavePath(`${slug}-r${sel.seq}.${ext}`, exportFormat === 'html' ? 'HTML' : 'ZIP', [ext]);
		if (!path) return;
		busy = true;
		try {
			const out = await exportRevision(id, sel.id, exportFormat, path);
			exportOpen = false;
			toasts.show(`Exported ${revTag(sel)} to ${out.path}${out.warnings.length ? ` · ${out.warnings.length} warnings` : ''}`, 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			busy = false;
		}
	}

	// ------------------------------------------------------------ overlay

	let ovl: HTMLDivElement | undefined = $state();
	function moveSplit(e: PointerEvent) {
		if (!ovl) return;
		const r = ovl.getBoundingClientRect();
		split = Math.max(0, Math.min(100, ((e.clientX - r.left) / r.width) * 100));
	}
	function onHandleDown(e: PointerEvent) {
		const h = e.currentTarget as HTMLElement;
		h.setPointerCapture(e.pointerId);
		const move = (ev: PointerEvent) => moveSplit(ev);
		const up = () => {
			h.removeEventListener('pointermove', move);
			h.removeEventListener('pointerup', up);
		};
		h.addEventListener('pointermove', move);
		h.addEventListener('pointerup', up);
	}
	function onHandleKey(e: KeyboardEvent) {
		if (e.key === 'ArrowLeft') split = Math.max(0, split - 4);
		else if (e.key === 'ArrowRight') split = Math.min(100, split + 4);
		else return;
		e.preventDefault();
	}

	let frameA: RevisionFrame | undefined = $state();
	let frameB: RevisionFrame | undefined = $state();

	function replay() {
		replayKey++;
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && !restoreOpen && !checkpointOpen && !exportOpen && !(e.target as HTMLElement)?.closest?.('input, textarea, select')) {
			void goto(`/studio/${id}`);
		}
	}
</script>

<svelte:window onkeydown={onKey} />
<svelte:head><title>{name ? `${name} · History · Kiln` : 'History · Kiln'}</title></svelte:head>

<div class="history-page">
	<header class="topbar titlebar has-traffic" data-tauri-drag-region>
		<a class="btn ghost icon sm" href="/studio/{id}" data-tip="Back to the Studio  Esc" aria-label="Back to the Studio"><ArrowLeft /></a>
		<div class="crumb">
			<a href="/studio/{id}" class="truncate">{name || 'Project'}</a>
			<span class="sepc">/</span>
			<span class="row" style="gap:6px"><span class="icon-sm"><History /></span>History</span>
		</div>
		<span class="spacer"></span>
		<button class="btn sm" disabled={!sel || busy} onclick={openCheckpoint} data-tip="Name this version so it's easy to find, compare and restore">
			<span class="icon-sm"><Flag /></span>{sel?.checkpoint ? 'Rename checkpoint' : 'Create checkpoint'}
		</button>
		<button class="btn sm" disabled={!sel || busy} onclick={() => (exportOpen = true)} data-tip="Export this revision as HTML or a ZIP">
			<span class="icon-sm"><Download /></span>Export this version
		</button>
		<button class="btn sm primary" disabled={!sel || isHead || busy} onclick={() => (restoreOpen = true)} data-tip={isHead ? 'This is the current version' : 'Bring these files back as a new revision'}>
			<span class="icon-sm"><RotateCcw /></span>Restore this version
		</button>
		<div class="vdivider"></div>
		<a class="btn sm ghost" href="/studio/{id}"><span class="icon-sm"><X /></span>Close</a>
	</header>

	{#if loadError}
		<div class="center">
			<EmptyState icon={History} title="Couldn't load the history">{loadError}</EmptyState>
		</div>
	{:else if !loaded}
		<div class="center subtle"><span class="spin icon-sm"><LoaderCircle /></span></div>
	{:else}
		<div class="hist">
			<aside class="hist-side">
				<div class="side-head">
					<div class="row">
						<h3>Revisions</h3>
						<span class="badge" data-testid="rev-count">{revs.length}</span>
						<span class="spacer"></span>
						<span class="icon-sm subtle" data-tip="Every agent and manual edit is a revision, stored in Kiln's app data (not in the project folder)"><Info /></span>
					</div>
					<div class="seg sm" role="radiogroup" aria-label="Show revisions">
						{#each [['all', 'All'], ['agent', 'Agent'], ['manual', 'Manual'], ['checkpoint', 'Checkpoints']] as [v, l] (v)}
							<button class:on={filter === v} role="radio" aria-checked={filter === v} onclick={() => (filter = v as RevFilter)}>{l}</button>
						{/each}
					</div>
				</div>
				<div class="timeline" role="listbox" aria-label="Revisions" tabindex="-1" onkeydown={onTimelineKey}>
					{#each groups as g (g.day)}
						<div class="day">{g.day}</div>
						{#each g.revs as r, i (r.id)}
							{@const k = kindOf(r)}
							{@const Icon = ICONS[k]}
							{@const chips = fileChips(r)}
							<div
								class="rev {k}"
								class:on={r.id === selId}
								class:last={i === g.revs.length - 1}
								data-rev={r.id}
								role="option"
								aria-selected={r.id === selId}
								tabindex={r.id === selId ? 0 : -1}
								onclick={() => select(r)}
								onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && select(r)}
							>
								<div class="ico"><Icon /></div>
								<div style="min-width:0">
									<div class="t">
										<span class="kind">{KIND_LABEL[k]} · {revTag(r)}</span>
										{#if r.id === head}<span class="badge accent current-tag">Current</span>{/if}
										<span class="time">{timeLabel(r.createdAt)}</span>
									</div>
									<div class="sum">{summaryOf(r)}</div>
									{#if r.checkpoint && r.label}<div class="xs subtle">{r.label}</div>{/if}
									{#if chips.shown.length}
										<div class="files">
											{#each chips.shown as p (p)}<span class="fchip">{p}</span>{/each}
											{#if chips.more}<span class="fchip">+{chips.more}</span>{/if}
										</div>
									{/if}
								</div>
							</div>
						{/each}
					{:else}
						<div class="empty small">No revisions of this kind yet.</div>
					{/each}
				</div>
			</aside>

			<section class="hist-main">
				{#if sel}
					{@const k = kindOf(sel)}
					<div class="detail" data-testid="rev-detail">
						<div class="row">
							<h2 class="truncate">{summaryOf(sel)}</h2>
							<span class="badge {BADGE[k]}">{KIND_LABEL[k]}</span>
							<span class="spacer"></span>
							<span class="small subtle">{revTag(sel)} · {dayLabel(sel.createdAt)}, {timeLabel(sel.createdAt)}</span>
						</div>
						{#if brief?.run?.prompt}
							<div class="prompt small"><span class="subtle xs" style="display:block;margin-bottom:2px">Prompt · {brief.run.provider} · {brief.run.model}</span>“{short(brief.run.prompt, 400)}”</div>
						{/if}
						{#if brief?.comments.length}
							<div class="clist small">
								{#each brief.comments as c (c.n)}
									<div><span class="pin">{c.n}</span><span class="grow">{c.body}</span><span class="badge {c.status === 'resolved' ? 'success' : c.status === 'review' ? 'warning' : ''}">{c.status === 'resolved' ? 'Resolved' : c.status === 'review' ? 'Needs review' : c.status}</span></div>
								{/each}
							</div>
						{/if}
						{#if sel.note}
							<div class="row small muted"><span class="icon-sm"><StickyNote /></span>{sel.note}</div>
						{:else if k === 'manual'}
							<div class="row small muted"><span class="icon-sm"><MousePointerClick /></span>{sel.source === 'code' ? 'Edited in the code view' : 'Edited in the preview'}</div>
						{/if}
					</div>

					<div class="cmpbar">
						<span class="muted">Compare</span>
						<span class="revpill">{revTag(sel)} · {short(summaryOf(sel))}</span>
						<span class="muted">with</span>
						<select class="select sm" aria-label="Compare with" bind:value={base}>
							<option value="prev">Previous revision</option>
							<option value="current">Current version</option>
							{#each checkpoints as c (c.id)}
								<option value="checkpoint:{c.id}">Checkpoint: {c.checkpoint}</option>
							{/each}
						</select>
						<span class="spacer"></span>
						{#if view !== 'code' && pair?.before}
							<button class="btn ghost sm" onclick={replay} data-tip={motionChanged ? 'Load both versions again to replay their animations side by side' : 'Load both versions again'}>
								<span class="icon-sm"><Play /></span>Replay{motionChanged ? ' animations' : ''}
							</button>
						{/if}
						<div class="seg sm" role="radiogroup" aria-label="Compare view">
							<button class:on={view === 'sbs'} role="radio" aria-checked={view === 'sbs'} onclick={() => (view = 'sbs')}><span class="icon-sm"><Columns2 /></span>Side by side</button>
							<button class:on={view === 'overlay'} role="radio" aria-checked={view === 'overlay'} onclick={() => (view = 'overlay')}><span class="icon-sm"><Split /></span>Overlay</button>
							<button class:on={view === 'code'} role="radio" aria-checked={view === 'code'} onclick={() => (view = 'code')}><span class="icon-sm"><FileDiffIcon /></span>Code diff</button>
						</div>
					</div>

					<div class="stage" data-testid="stage">
						{#if pair && !pair.before}
							<div class="callout narrow"><span class="icon-sm subtle"><Info /></span><span class="small">This is the first revision, or it's compared with itself: there's nothing to compare. Choose “Current version” or a checkpoint to see what changed.</span></div>
							{#if view !== 'code'}
								<div class="narrow single">
									<div class="pane-label"><span class="badge accent">This version</span>{revTag(pair.after)} · {summaryOf(pair.after)}</div>
									<div class="frame">
										<div class="frame-bar"><i></i><i></i><i></i><span class="url">{entry}</span></div>
										<div class="frame-body"><RevisionFrame {origin} projectId={id} revisionId={pair.after.id} file={entry} reloadKey={replayKey} title="{revTag(pair.after)} preview" /></div>
									</div>
								</div>
							{/if}
						{/if}
						{#if pair?.before && view === 'sbs'}
							<div class="sbs">
								<div>
									<div class="pane-label"><span class="badge">Before</span><span class="truncate">{revTag(pair.before)} · {summaryOf(pair.before)}</span><span class="spacer"></span><span class="xs subtle">{timeLabel(pair.before.createdAt)}</span></div>
									<div class="frame">
										<div class="frame-bar"><i></i><i></i><i></i><span class="url">{entry}</span></div>
										<div class="frame-body" data-side="before">
											<RevisionFrame bind:this={frameA} {origin} projectId={id} revisionId={pair.before.id} file={entry} marks={marks?.before ?? []} reloadKey={replayKey} title="Before · {revTag(pair.before)}" onScroll={(x, y) => frameB?.scrollTo(x, y)} />
										</div>
									</div>
								</div>
								<div>
									<div class="pane-label"><span class="badge accent">After</span><span class="truncate">{revTag(pair.after)} · {summaryOf(pair.after)}</span><span class="spacer"></span><span class="xs subtle">{timeLabel(pair.after.createdAt)}</span></div>
									<div class="frame">
										<div class="frame-bar"><i></i><i></i><i></i><span class="url">{entry}</span></div>
										<div class="frame-body" data-side="after">
											<RevisionFrame bind:this={frameB} {origin} projectId={id} revisionId={pair.after.id} file={entry} marks={marks?.after ?? []} reloadKey={replayKey} title="After · {revTag(pair.after)}" onScroll={(x, y) => frameA?.scrollTo(x, y)} />
										</div>
									</div>
								</div>
							</div>
							<p class="small subtle foot">
								{#if marks && !marks.before.length && !marks.after.length}
									No element of {entry} changed{diffs?.length ? `: the difference is in ${diffs.map((d) => d.path).join(', ')}` : ''}.
								{:else}
									Changed elements of {entry} are outlined. Scrolling one side scrolls the other.
								{/if}
							</p>
						{:else if pair?.before && view === 'overlay'}
							<div class="ovl" bind:this={ovl} style:--split="{split}%">
								<div class="frame">
									<div class="frame-bar"><i></i><i></i><i></i><span class="url">{entry}</span></div>
									<div class="frame-body layers">
										<div class="layer before"><RevisionFrame bind:this={frameA} {origin} projectId={id} revisionId={pair.before.id} file={entry} reloadKey={replayKey} title="Before · {revTag(pair.before)}" onScroll={(x, y) => frameB?.scrollTo(x, y)} /></div>
										<div class="layer after" data-testid="overlay-after"><RevisionFrame bind:this={frameB} {origin} projectId={id} revisionId={pair.after.id} file={entry} reloadKey={replayKey} title="After · {revTag(pair.after)}" onScroll={(x, y) => frameA?.scrollTo(x, y)} /></div>
										<span class="badge tag l">Before · {revTag(pair.before)}</span>
										<span class="badge accent tag r">After · {revTag(pair.after)}</span>
										<div
											class="handle"
											role="slider"
											tabindex="0"
											aria-label="Before and after split"
											aria-valuemin={0}
											aria-valuemax={100}
											aria-valuenow={Math.round(split)}
											onpointerdown={onHandleDown}
											onkeydown={onHandleKey}
										>
											<span><ChevronsLeftRight /></span>
										</div>
									</div>
								</div>
							</div>
							<p class="small subtle foot">Drag the handle, or use ← → when it's focused.</p>
						{:else if pair && view === 'code'}
							<div class="row narrow-wide" style="margin-bottom:10px">
								<span class="small muted">Comparing <b>{pair.before ? revTag(pair.before) : 'nothing'}</b> → <b>{revTag(pair.after)}</b></span>
								<span class="spacer"></span><span class="xs subtle">Unified diff · project files only</span>
							</div>
							{#if diffError}
								<div class="callout danger narrow-wide"><span class="small">{diffError}</span></div>
							{:else if !diffs}
								<div class="center subtle"><span class="spin icon-sm"><LoaderCircle /></span></div>
							{:else if !diffs.length}
								<div class="empty">
									<div class="empty-icon"><FileDiffIcon /></div>
									<b style="color:var(--text)">No file changes</b>
									<span class="small">These two versions are identical. Checkpoints only name a version.</span>
								</div>
							{:else}
								{#each diffs as d (d.path)}
									<div class="diff" data-file={d.path}>
										<div class="diff-head">
											<span class="icon-sm subtle"><FileCode /></span>
											<span class="mono" style="font-weight:600">{d.path}</span>
											{#if d.status !== 'changed'}<span class="badge {d.status === 'added' ? 'success' : 'danger'}">{d.status === 'added' ? 'New file' : 'Deleted'}</span>{/if}
											<span class="add mono small">+{d.added}</span><span class="del mono small">−{d.removed}</span>
											<span class="spacer"></span>
											{#if sel.id === head && d.status !== 'removed'}
												<a class="btn ghost sm" href="/studio/{id}?file={encodeURIComponent(d.path)}"><span class="icon-sm"><ExternalLink /></span>Open in code view</a>
											{/if}
										</div>
										{#if d.binary}
											<div class="dl hunk"><span>Binary file (not shown)</span></div>
										{:else}
											{#each d.lines as l, i (i)}
												{#if l.kind === 'hunk'}
													<div class="dl hunk"><span>{l.text}</span></div>
												{:else}
													<div class="dl {l.kind === 'context' ? '' : l.kind}"><span class="n">{l.old ?? ''}</span><span class="n">{l.new ?? ''}</span><span class="m">{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ''}</span><span>{l.text}</span></div>
												{/if}
											{/each}
											{#if d.truncated}<div class="dl hunk"><span>… more lines not shown</span></div>{/if}
										{/if}
									</div>
								{/each}
							{/if}
						{/if}
					</div>
				{:else}
					<div class="center">
						<EmptyState icon={History} title="No revisions yet">Edits made by you or the agent show up here.</EmptyState>
					</div>
				{/if}
			</section>
		</div>
	{/if}
</div>

<Modal open={restoreOpen} title="Restore {sel ? revTag(sel) : ''}?" width={460} {busy} onclose={() => (restoreOpen = false)}>
	<p class="muted">The project files go back to how they were at this revision. Restoring adds a <b>new</b> revision on top of the history: nothing is lost, and you can undo it.</p>
	<div class="callout info"><span class="small">Comments stay attached. Any whose element no longer exists are marked <b>orphaned</b> instead of deleted.</span></div>
	<label class="check"><input type="checkbox" bind:checked={restoreCheckpoint} /> Create a checkpoint of the current version first</label>
	{#snippet foot()}
		<button class="btn" onclick={() => (restoreOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={doRestore} disabled={busy}><span class="icon-sm"><RotateCcw /></span>Restore</button>
	{/snippet}
</Modal>

<Modal open={checkpointOpen} title={sel?.checkpoint ? 'Rename checkpoint' : 'Create checkpoint'} subtitle={sel ? (isHead ? 'The current version' : `${revTag(sel)} · ${summaryOf(sel)}`) : ''} width={440} {busy} onclose={() => (checkpointOpen = false)}>
	<div class="field"><label class="label" for="cp-name">Name</label><input class="input" id="cp-name" bind:value={cpName} maxlength="120" placeholder="Client review v1" onkeydown={(e) => e.key === 'Enter' && void saveCheckpoint()} /></div>
	<div class="field">
		<label class="label" for="cp-note">Note <span class="subtle" style="font-weight:400">(optional)</span></label>
		<textarea class="textarea" id="cp-note" rows="3" bind:value={cpNote} maxlength="2000" placeholder="What's in this version?"></textarea>
	</div>
	<p class="hint">Checkpoints are named revisions. They're easy to find, compare against and restore.</p>
	{#snippet foot()}
		{#if sel?.checkpoint}
			<button class="btn ghost" disabled={busy} onclick={() => ((cpName = ''), void createCheckpoint(id, sel.id, '', null).then(() => ((checkpointOpen = false), load(sel.id))))}>Remove name</button>
			<span class="spacer"></span>
		{/if}
		<button class="btn" onclick={() => (checkpointOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={saveCheckpoint} disabled={busy || !cpName.trim()}><span class="icon-sm"><Flag /></span>{sel?.checkpoint ? 'Save' : 'Create checkpoint'}</button>
	{/snippet}
</Modal>

<Modal open={exportOpen} title="Export {sel ? revTag(sel) : ''}" width={460} {busy} onclose={() => (exportOpen = false)}>
	<div class="col" style="gap:6px">
		<label class="check card card-pad opt"><input type="radio" name="fmt" value="html" bind:group={exportFormat} /> <span class="grow"><b>HTML</b> <span class="subtle small">· single file, CSS, JS and images inlined</span></span></label>
		<label class="check card card-pad opt"><input type="radio" name="fmt" value="zip" bind:group={exportFormat} /> <span class="grow"><b>ZIP</b> <span class="subtle small">· the project folder at this revision</span></span></label>
	</div>
	<p class="hint">Exports this revision only. Your current files are not changed. PDF and PNG come with the export update.</p>
	{#snippet foot()}
		<button class="btn" onclick={() => (exportOpen = false)} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={doExport} disabled={busy}><span class="icon-sm"><Download /></span>Export…</button>
	{/snippet}
</Modal>

<style>
	.history-page {
		height: 100vh;
		display: grid;
		grid-template-rows: 46px 1fr;
		min-height: 0;
	}
	.topbar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding-right: 10px;
		background: var(--surface);
		border-bottom: 1px solid var(--border);
	}
	.topbar .btn,
	.topbar a {
		-webkit-app-region: no-drag;
	}
	.crumb {
		display: flex;
		align-items: center;
		gap: 6px;
		font-weight: 600;
		min-width: 0;
	}
	.crumb a {
		color: var(--text);
	}
	.crumb .sepc {
		color: var(--text-3);
		font-weight: 400;
	}
	.vdivider {
		width: 1px;
		align-self: stretch;
		margin: 10px 2px;
		background: var(--border);
	}
	.center {
		display: grid;
		place-items: center;
		height: 100%;
	}
	.hist {
		display: grid;
		grid-template-columns: 320px 1fr;
		min-height: 0;
	}
	.hist-side {
		border-right: 1px solid var(--border);
		background: var(--surface-2);
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.side-head {
		padding: 12px 12px 8px;
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	.side-head .seg {
		align-self: flex-start;
	}
	.timeline {
		flex: 1;
		overflow: auto;
		padding: 0 8px 16px;
		outline: none;
	}
	.day {
		padding: 14px 8px 6px;
		font-size: 11px;
		font-weight: 600;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.rev {
		position: relative;
		display: grid;
		grid-template-columns: 28px 1fr;
		gap: 10px;
		padding: 9px 10px;
		border-radius: var(--r-md);
		cursor: pointer;
		border: 1px solid transparent;
		outline: none;
	}
	.rev:hover {
		background: var(--surface-3);
	}
	.rev:focus-visible {
		box-shadow: 0 0 0 2px var(--accent-soft);
	}
	.rev.on {
		background: var(--surface);
		border-color: var(--border);
		box-shadow: var(--shadow-sm);
	}
	.rev::before {
		content: '';
		position: absolute;
		left: 23px;
		top: 38px;
		bottom: -10px;
		width: 1px;
		background: var(--border-strong);
	}
	.rev.last::before {
		display: none;
	}
	.ico {
		width: 28px;
		height: 28px;
		border-radius: 8px;
		display: grid;
		place-items: center;
		background: var(--surface);
		border: 1px solid var(--border);
		color: var(--text-2);
		position: relative;
		z-index: 1;
	}
	.ico :global(svg) {
		width: 14px;
		height: 14px;
	}
	.rev.agent .ico {
		background: var(--accent-soft);
		border-color: transparent;
		color: var(--accent);
	}
	.rev.checkpoint .ico {
		background: var(--text);
		color: var(--surface);
		border-color: transparent;
	}
	.rev.restore .ico {
		background: var(--warning-soft);
		border-color: transparent;
		color: var(--warning);
	}
	.t {
		display: flex;
		align-items: baseline;
		gap: 6px;
	}
	.t .kind {
		font-size: 11px;
		font-weight: 600;
		color: var(--text-3);
	}
	.t .time {
		margin-left: auto;
		font-size: 11px;
		color: var(--text-3);
		white-space: nowrap;
	}
	.sum {
		margin-top: 2px;
		color: var(--text);
		line-height: 1.4;
		overflow-wrap: anywhere;
	}
	.rev.checkpoint .sum {
		font-weight: 650;
	}
	.files {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin-top: 6px;
	}
	.fchip {
		display: inline-flex;
		align-items: center;
		height: 20px;
		padding: 0 6px;
		border-radius: 5px;
		background: var(--surface-2);
		border: 1px solid var(--border);
		font: 11px var(--font-mono);
		color: var(--text-2);
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.add {
		color: var(--success);
	}
	.del {
		color: var(--danger);
	}
	.current-tag {
		margin-left: 6px;
	}
	.hist-main {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
	}
	.detail {
		padding: 14px 20px 12px;
		border-bottom: 1px solid var(--border);
		background: var(--surface);
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	.prompt {
		padding: 8px 12px;
		border-left: 3px solid var(--accent);
		background: var(--surface-2);
		border-radius: 0 var(--r-sm) var(--r-sm) 0;
		color: var(--text-2);
	}
	.clist {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.clist div {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.pin {
		width: 18px;
		height: 18px;
		border-radius: 50% 50% 50% 2px;
		background: var(--comment);
		color: #fff;
		font-size: 10px;
		font-weight: 700;
		display: grid;
		place-items: center;
		flex: none;
	}
	.cmpbar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 10px 20px;
		border-bottom: 1px solid var(--border);
		background: var(--surface);
		flex-wrap: wrap;
	}
	.cmpbar .select {
		width: auto;
	}
	.revpill {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 10px;
		border-radius: var(--r-sm);
		background: var(--surface-2);
		border: 1px solid var(--border);
		font-weight: 560;
		white-space: nowrap;
	}
	.stage {
		flex: 1;
		overflow: auto;
		background: var(--canvas);
		padding: 20px;
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.narrow {
		max-width: 760px;
		width: 100%;
		margin: 0 auto 16px;
	}
	.narrow-wide {
		max-width: 980px;
		width: 100%;
		margin-left: auto;
		margin-right: auto;
	}
	.single {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-height: 420px;
	}
	.single .frame {
		flex: 1;
	}
	.sbs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 20px;
		flex: 1;
		min-height: 420px;
	}
	.sbs > div {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.sbs .frame {
		flex: 1;
	}
	.pane-label {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-bottom: 8px;
		font-weight: 560;
		min-width: 0;
	}
	.frame {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		overflow: hidden;
		box-shadow: var(--shadow-md);
		display: flex;
		flex-direction: column;
		min-height: 360px;
	}
	.frame-bar {
		height: 26px;
		flex: none;
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 0 9px;
		border-bottom: 1px solid var(--border);
		background: var(--surface-2);
	}
	.frame-bar i {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--border-strong);
		display: block;
	}
	.frame-bar .url {
		margin-left: 8px;
		font: 10.5px var(--font-mono);
		color: var(--text-3);
	}
	.frame-body {
		flex: 1;
		position: relative;
		min-height: 0;
	}
	.foot {
		text-align: center;
		margin-top: 14px;
	}
	.ovl {
		position: relative;
		max-width: 980px;
		width: 100%;
		margin: 0 auto;
		flex: 1;
		display: flex;
		flex-direction: column;
		min-height: 420px;
		user-select: none;
	}
	.ovl .frame {
		flex: 1;
	}
	.layers .layer {
		position: absolute;
		inset: 0;
	}
	.layers .layer.after {
		clip-path: inset(0 0 0 var(--split, 50%));
	}
	.handle {
		position: absolute;
		top: 0;
		bottom: 0;
		left: var(--split, 50%);
		width: 14px;
		margin-left: -7px;
		cursor: ew-resize;
		z-index: 3;
		outline: none;
	}
	.handle::before {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		left: 6px;
		width: 2px;
		background: var(--accent);
	}
	.handle span {
		position: absolute;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		width: 28px;
		height: 28px;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-text);
		display: grid;
		place-items: center;
		box-shadow: var(--shadow-md);
	}
	.handle span :global(svg) {
		width: 15px;
		height: 15px;
	}
	.handle:focus-visible span {
		box-shadow: 0 0 0 3px var(--accent-soft), var(--shadow-md);
	}
	.tag {
		position: absolute;
		top: 10px;
		z-index: 2;
		pointer-events: none;
	}
	.tag.l {
		left: 10px;
	}
	.tag.r {
		right: 10px;
	}
	.diff {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		overflow: hidden;
		max-width: 980px;
		width: 100%;
		margin: 0 auto 16px;
		flex: none;
	}
	.diff-head {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 12px;
		border-bottom: 1px solid var(--border);
		background: var(--surface-2);
	}
	.dl {
		display: grid;
		grid-template-columns: 44px 44px 18px 1fr;
		font: 12px/1.65 var(--font-mono);
	}
	.dl span {
		padding: 0 6px;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.dl .n {
		text-align: right;
		color: var(--text-3);
		user-select: none;
	}
	.dl .m {
		text-align: center;
		user-select: none;
	}
	.dl.add {
		background: var(--success-soft);
	}
	.dl.add .m {
		color: var(--success);
	}
	.dl.del {
		background: var(--danger-soft);
	}
	.dl.del .m {
		color: var(--danger);
	}
	.dl.hunk {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.dl.hunk span:last-child {
		grid-column: 1 / -1;
		padding: 2px 10px;
	}
	.opt {
		padding: 10px 12px;
	}
	.spin {
		display: inline-block;
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
