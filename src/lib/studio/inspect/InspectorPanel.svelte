<!--
	The Studio's right-hand panel (requirements SE-1…SE-3, SM-2): the selected
	element's breadcrumb, source location, HTML and key computed styles; manual
	edits (ME-1…ME-4: text, styles, link and image, delete, duplicate, move);
	and Layers, the page's element tree.
-->
<script lang="ts">
	import {
		ArrowDown,
		ArrowDownToLine,
		ArrowLeft,
		ArrowRight,
		ArrowUp,
		ArrowUpToLine,
		ChevronDown,
		ChevronRight,
		Copy,
		CopyPlus,
		FileCode2,
		Layers,
		MessageSquare,
		MessageSquarePlus,
		MousePointerClick,
		ScanSearch,
		Pencil,
		Sparkles,
		Trash2,
		TriangleAlert,
		Type,
		Undo2,
		X
	} from '@lucide/svelte';
	import { tick } from 'svelte';
	import type { ElementHtml, PreviewApi } from '#lib/ipc/preview.ts';
	import CommentsPanel from '#lib/studio/comments/CommentsPanel.svelte';
	import type { CommentHooks } from '#lib/studio/comments/hooks.ts';
	import StylePanel from '#lib/studio/edit/StylePanel.svelte';
	import type { EditHooks } from '#lib/studio/edit/hooks.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import type { Inspection } from './inspection.svelte.ts';
	import { styleGroups } from './styles.ts';
	import { expandTo, layerRows, navigate, shortName } from './tree.ts';

	interface Props {
		insp: Inspection;
		api: PreviewApi;
		projectId: string;
		/** Show a file at a line in the code view. */
		onOpenCode: (file: string, line: number) => void;
		/** Put the cursor in the composer (the selection is already attached). */
		onAsk: () => void;
		onClose: () => void;
		/** Manual editing; without it the panel only inspects. */
		editing?: EditHooks;
		/** Comments; without them there is no Comments tab. */
		commenting?: CommentHooks;
		/** Open this tab (bumped from outside, e.g. after leaving a comment). */
		show?: { tab: 'inspect' | 'layers' | 'comments'; seq: number } | null;
	}

	let { insp, api, projectId, onOpenCode, onAsk, onClose, editing, commenting, show = null }: Props = $props();

	let tab = $state<'inspect' | 'layers' | 'comments'>('inspect');
	$effect(() => {
		if (show) tab = show.tab;
	});
	let source = $state<ElementHtml | null>(null);
	let sourceError = $state<string | null>(null);
	let layersEl: HTMLDivElement | undefined = $state();

	const one = $derived(insp.selected.length === 1 ? insp.get(insp.selected[0]) : null);
	const details = $derived(one && insp.details?.id === one.id ? insp.details : null);
	const groups = $derived(details ? styleGroups(details.styles, details.rect) : []);
	const chain = $derived(one ? insp.chain(one.id) : []);
	const can = (dir: 'parent' | 'child' | 'next' | 'prev') => !!one && !!navigate(insp.tree, insp.runtime, one.id, dir);

	// The selected element's source, from the file as it is on disk.
	$effect(() => {
		const p = one;
		const file = insp.file;
		const hash = insp.map?.hash;
		source = null;
		sourceError = null;
		if (p?.kind !== 'source' || !hash) return;
		let live = true;
		api
			.elementHtml(projectId, file, p.id)
			.then((s) => live && (source = s))
			.catch((e: Error) => live && (sourceError = e.message));
		return () => {
			live = false;
		};
	});

	const html = $derived(one?.kind === 'runtime' ? one.rt.html : (source?.html ?? ''));

	async function copyHtml() {
		try {
			await navigator.clipboard.writeText(html);
			toasts.show('HTML copied', 'success');
		} catch {
			toasts.show("Couldn't copy to the clipboard", 'error');
		}
	}

	// Layers: collapsed rows, opened up to the selection.
	let collapsed = $state(new Set<string>());
	let collapsedFor = '';
	$effect(() => {
		const key = `${insp.file}`;
		if (key === collapsedFor || !insp.map) return;
		collapsedFor = key;
		// Start with the top two levels open.
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- built here, then assigned whole
		const deep = new Set<string>();
		const depth = (id: string) => insp.chain(id).length - 1;
		for (const [id, kids] of insp.tree.children) if (id && kids.length && depth(id) >= 2) deep.add(id);
		collapsed = deep;
	});
	$effect(() => {
		const ids = insp.selected;
		if (!ids.length) return;
		const next = expandTo(insp.tree, insp.runtime, collapsed, ids);
		if (next.size !== collapsed.size) collapsed = next;
		if (tab === 'layers') void tick().then(() => layersEl?.querySelector('.layer.sel')?.scrollIntoView({ block: 'nearest' }));
	});

	const rows = $derived.by(() => {
		const base = layerRows(insp.tree, collapsed);
		// Runtime elements that were picked show under the element they sit in.
		const extra = Object.keys(insp.runtime).filter((id) => insp.selected.includes(id));
		for (const id of extra) {
			const anchor = insp.runtime[id].anchorId;
			const at = base.findIndex((r) => r.id === anchor);
			const row = { id, depth: at >= 0 ? base[at].depth + 1 : 0, hasChildren: false };
			if (at >= 0) base.splice(at + 1, 0, row);
			else base.push(row);
		}
		return base;
	});

	function toggleRow(id: string) {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- copied, then assigned whole
		const next = new Set(collapsed);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		collapsed = next;
	}

	function pick(e: MouseEvent, id: string) {
		if (e.shiftKey) insp.toggle(id);
		else insp.select([id], { reveal: true });
	}

	const KEYS: [string, string][] = [
		['V', 'Select mode'],
		['⇧ click', 'Add to the selection'],
		['⇧↵', 'Select the parent'],
		['↵', 'Select the first child'],
		['⇥ / ⇧⇥', 'Next / previous sibling'],
		['Esc', 'Clear the selection']
	];
</script>

<aside class="inspector" aria-label="Inspector" data-tour="studio.inspector">
	<div class="tabs ihead" role="tablist">
		<button role="tab" aria-selected={tab === 'inspect'} class:on={tab === 'inspect'} onclick={() => (tab = 'inspect')} data-tip="The selected element">
			<ScanSearch size={14} />Inspect
		</button>
		<button role="tab" aria-selected={tab === 'layers'} class:on={tab === 'layers'} onclick={() => (tab = 'layers')} data-tip="Every element of the page, as a tree">
			<Layers size={14} />Layers
		</button>
		{#if commenting}
			<button role="tab" aria-selected={tab === 'comments'} class:on={tab === 'comments'} onclick={() => (tab = 'comments')} data-tip="Comments for the agent">
				<MessageSquare size={14} />Comments{#if commenting.comments.open.length}<span class="badge comment xs" data-testid="open-comments">{commenting.comments.open.length}</span>{/if}
			</button>
		{/if}
		<span class="spacer"></span>
		<button class="btn ghost icon sm close" aria-label="Hide the Inspector" data-tip="Hide the Inspector  I" onclick={onClose}><X /></button>
	</div>

	{#if tab === 'inspect'}
		<div class="scroll" role="tabpanel" aria-label="Inspect">
			{#if !insp.selected.length}
				<div class="empty">
					<div class="empty-icon"><MousePointerClick /></div>
					<b>Select an element</b>
					<p class="small">Click anything in the preview to inspect it, or attach it to a message for the agent.</p>
					<div class="keys">
						{#each KEYS as [k, what] (k)}
							<span class="kbd">{k}</span><span class="small muted">{what}</span>
						{/each}
					</div>
				</div>
			{:else if insp.selected.length > 1}
				<div class="isec">
					<div class="isec-h">Selection</div>
					<b>{insp.selected.length} elements</b>
					<div class="multi">
						{#each insp.selected as id (id)}
							{@const p = insp.get(id)}
							<button class="ctx-chip" onclick={() => insp.select([id], { reveal: true })} data-tip="Inspect only this one">
								{insp.name(id)}<span class="subtle">{p?.kind === 'source' ? `:${p.el.line}` : ' · runtime'}</span>
							</button>
						{/each}
					</div>
					<div class="row">
						<button class="btn primary sm" onclick={onAsk} data-tip="They're attached to your next message"><Sparkles size={14} />Ask the agent about them</button>
						{#if commenting}
							<button class="btn sm" onclick={() => commenting.onComment([...insp.selected])} data-tip="One comment about all of them"><MessageSquarePlus size={14} />Comment on all</button>
						{/if}
					</div>
				</div>
			{:else if one}
				<div class="isec">
					<div class="row">
						<b class="mono title">{insp.name(one.id)}</b><span class="spacer"></span>
						{#if details}<span class="xs subtle">{Math.round(details.rect.w)} × {Math.round(details.rect.h)}</span>{/if}
					</div>
					<nav class="crumbs" aria-label="Element path">
						{#each chain as id, i (id)}
							{#if i}<span aria-hidden="true">›</span>{/if}
							<button class:cur={id === one.id} aria-current={id === one.id ? 'true' : undefined} onclick={() => insp.select([id], { reveal: true })} data-tip="Select {insp.name(id)}">
								{insp.name(id)}
							</button>
						{/each}
					</nav>
					{#if one.kind === 'source'}
						<button class="src-link" onclick={() => onOpenCode(insp.file, one.el.line)} data-tip="Show it in the code view">
							<FileCode2 size={14} />{insp.file}<span class="subtle">:{one.el.line}{one.el.endLine > one.el.line ? `–${one.el.endLine}` : ''}</span>
							<span class="spacer"></span><ArrowRight size={14} />
						</button>
					{:else}
						<div class="callout warning small slim">
							<TriangleAlert size={14} />
							<span>Created at runtime by the page's script, so it has no line in {insp.file}. The agent gets its selector and current HTML instead.</span>
						</div>
						<code class="selector" data-tip="CSS selector in the live page">{one.rt.selector}</code>
					{/if}
					<div class="nav-btns">
						<button class="btn ghost icon sm" aria-label="Select the parent" data-tip="Parent  ⇧↵" disabled={!can('parent')} onclick={() => insp.move('parent')}><ArrowUpToLine /></button>
						<button class="btn ghost icon sm" aria-label="Select the first child" data-tip="First child  ↵" disabled={!can('child')} onclick={() => insp.move('child')}><ArrowDownToLine /></button>
						<button class="btn ghost icon sm" aria-label="Select the previous sibling" data-tip="Previous sibling  ⇧⇥" disabled={!can('prev')} onclick={() => insp.move('prev')}><ArrowLeft /></button>
						<button class="btn ghost icon sm" aria-label="Select the next sibling" data-tip="Next sibling  ⇥" disabled={!can('next')} onclick={() => insp.move('next')}><ArrowRight /></button>
						<span class="spacer"></span>
						{#if commenting}
							<button class="btn ghost sm" onclick={() => commenting.onComment([one.id])} data-tip="Leave a note for the agent on this element  C"><MessageSquarePlus size={14} />Comment</button>
						{/if}
						<button class="btn sm" onclick={onAsk} data-tip="It's attached to your next message"><Sparkles size={14} />Ask the agent</button>
					</div>
					{#if editing && one.kind === 'source'}
						{@const el = one.el}
						<div class="nav-btns edit-btns" role="group" aria-label="Edit element">
							<button class="btn ghost icon sm" aria-label="Edit text" data-tip={el.textEditable ? 'Edit the text in place  T' : 'Only elements with plain text can be edited in place'} disabled={!el.textEditable} onclick={() => editing.onEditText(el.id)}><Type /></button>
							<button class="btn ghost icon sm" aria-label="Duplicate" data-tip="Duplicate  ⌘D" disabled={!el.confident} onclick={() => editing.onEdit(el.id, { kind: 'duplicate' })}><CopyPlus /></button>
							<button class="btn ghost icon sm" aria-label="Move up" data-tip="Swap with the previous sibling  ⌥↑" disabled={!el.confident || !can('prev')} onclick={() => editing.onEdit(el.id, { kind: 'move', up: true })}><ArrowUp /></button>
							<button class="btn ghost icon sm" aria-label="Move down" data-tip="Swap with the next sibling  ⌥↓" disabled={!el.confident || !can('next')} onclick={() => editing.onEdit(el.id, { kind: 'move', up: false })}><ArrowDown /></button>
							<span class="spacer"></span>
							<button class="btn ghost icon sm danger" aria-label="Delete" data-tip="Delete from the source  ⌫" disabled={!el.confident || el.tag === 'body'} onclick={() => editing.onEdit(el.id, { kind: 'delete' })}><Trash2 /></button>
						</div>
					{/if}
				</div>

				{#if editing && one.kind === 'source'}
					<StylePanel
						{api}
						{projectId}
						file={insp.file}
						hash={insp.map?.hash ?? ''}
						el={one.el}
						{details}
						tokens={editing.tokens}
						dsName={editing.dsName}
						files={editing.files}
						onLive={editing.onLive}
						onEdit={(edit) => editing.onEdit(one.id, edit)}
					/>
				{/if}

				{#if details?.text}
					<div class="isec">
						<div class="isec-h">Text</div>
						<p class="small text">{details.text}</p>
					</div>
				{/if}

				<div class="isec">
					<div class="isec-h">
						HTML{#if one.kind === 'runtime'}<span class="badge warning xs">live snapshot</span>{/if}
						<span class="spacer"></span>
						<button class="btn ghost icon sm" aria-label="Copy HTML" data-tip="Copy the HTML" disabled={!html} onclick={copyHtml}><Copy /></button>
					</div>
					{#if sourceError}
						<p class="xs subtle">{sourceError}</p>
					{:else if html}
						<pre class="html" data-testid="element-html">{html}</pre>
						{#if source?.truncated}<p class="xs subtle">Cut short; open it in the code view for the rest.</p>{/if}
					{:else}
						<p class="xs subtle">Loading…</p>
					{/if}
				</div>

				{#each editing && one.kind === 'source' ? [] : groups as g (g.title)}
					<div class="isec">
						<div class="isec-h">{g.title}</div>
						<dl class="styles">
							{#each g.rows as r (r.label)}
								<dt>{r.label}</dt>
								<dd>{#if r.color}<span class="swatch" style:background={r.color}></span>{/if}<span class="mono" title={r.value}>{r.value}</span></dd>
							{/each}
						</dl>
					</div>
				{/each}
			{/if}
		</div>
		{#if editing}
			<div class="edits-foot" data-testid="edits-foot">
				<Pencil size={14} class="subtle" />
				<span class="small muted grow">
					{#if editing.count}<b>{editing.count}</b> manual edit{editing.count === 1 ? '' : 's'} · saved as revisions{:else}No manual edits yet{/if}
				</span>
				{#if editing.count}
					<button class="btn sm" disabled={!editing.canUndo} onclick={editing.onUndo} data-tip="Undo the last change  ⌘Z"><Undo2 size={14} />Undo</button>
				{/if}
			</div>
		{/if}
	{:else if tab === 'comments' && commenting}
		<CommentsPanel
			comments={commenting.comments}
			running={commenting.running}
			file={insp.file}
			onSelect={commenting.onSelect}
			onAttach={commenting.onAttach}
			onSend={commenting.onSend}
		/>
	{:else}
		<div class="scroll layers" role="tabpanel" tabindex="-1" aria-label="Layers" bind:this={layersEl} onmouseleave={() => (insp.highlight = null)}>
			{#if !rows.length}
				<p class="small subtle pad">No elements yet.</p>
			{/if}
			{#each rows as r (r.id)}
				{@const p = insp.get(r.id)}
				<div
					class="layer"
					class:sel={insp.selected.includes(r.id)}
					style:padding-left="{8 + r.depth * 14}px"
					role="treeitem"
					aria-selected={insp.selected.includes(r.id)}
					aria-level={r.depth + 1}
					aria-expanded={r.hasChildren ? !collapsed.has(r.id) : undefined}
					tabindex="-1"
					data-layer={r.id}
					onmouseenter={() => (insp.highlight = r.id)}
					onclick={(e) => pick(e, r.id)}
					onkeydown={(e) => e.key === 'Enter' && pick(e as unknown as MouseEvent, r.id)}
				>
					{#if r.hasChildren}
						<button
							class="twisty"
							aria-label={collapsed.has(r.id) ? 'Expand' : 'Collapse'}
							onclick={(e) => {
								e.stopPropagation();
								toggleRow(r.id);
							}}
						>
							{#if collapsed.has(r.id)}<ChevronRight size={12} />{:else}<ChevronDown size={12} />{/if}
						</button>
					{:else}
						<span class="twisty"></span>
					{/if}
					{#if p?.kind === 'source'}
						<span class="tag">{p.el.tag}</span><span class="cls">{shortName(p.el).slice(p.el.tag.length)}</span>
						<span class="spacer"></span><span class="ln">{p.el.line}</span>
					{:else if p}
						<span class="tag">{p.rt.tag}</span><span class="cls">{shortName({ tag: '', classes: p.rt.classes })}</span>
						<span class="spacer"></span><span class="badge warning xs" data-tip="Created by the page's script; no source line">runtime</span>
					{/if}
				</div>
			{/each}
		</div>
	{/if}
</aside>

<style>
	.edits-foot {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 14px;
		min-height: 42px;
		border-top: 1px solid var(--border);
		background: var(--surface);
	}
	.edit-btns {
		padding-top: 6px;
		border-top: 1px dashed var(--border);
	}
	.danger:not(:disabled):hover {
		color: var(--danger);
	}
	.inspector {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--surface);
		border-left: 1px solid var(--border);
	}
	.ihead {
		padding: 0 6px 0 8px;
		align-items: center;
	}
	.ihead button[role='tab'] {
		gap: 5px;
		font-size: 12.5px;
		padding: 0 7px;
	}
	.ihead .close {
		margin: 4px 0;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow: auto;
	}
	.empty {
		padding: 36px 18px;
	}
	.empty b {
		color: var(--text);
	}
	.keys {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 10px;
		align-items: center;
		text-align: left;
		margin-top: 6px;
	}
	.keys .kbd {
		justify-self: end;
	}
	.isec {
		padding: 12px 14px;
		border-bottom: 1px solid var(--border);
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}
	.isec-h {
		display: flex;
		align-items: center;
		gap: 6px;
		min-height: 22px;
		font-size: 11px;
		font-weight: 650;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--text-3);
	}
	.isec-h .badge {
		text-transform: none;
		letter-spacing: 0;
	}
	.title {
		font-size: 13px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.crumbs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px;
		font: 11.5px var(--font-mono);
		color: var(--text-3);
	}
	.crumbs button {
		border: 0;
		background: none;
		padding: 1px 3px;
		border-radius: 4px;
		color: var(--text-2);
		font: inherit;
		cursor: pointer;
	}
	.crumbs button:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.crumbs button.cur {
		color: var(--accent);
		font-weight: 600;
	}
	.src-link {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 8px;
		border-radius: 7px;
		background: var(--surface-2);
		font: 11.5px var(--font-mono);
		color: var(--text-2);
		border: 0;
		width: 100%;
		cursor: pointer;
		text-align: left;
	}
	.src-link:hover {
		color: var(--text);
	}
	.selector {
		font-size: 11px;
		padding: 6px 8px;
		border-radius: 7px;
		background: var(--surface-2);
		word-break: break-all;
	}
	.slim {
		padding: 8px 10px;
		gap: 8px;
	}
	.nav-btns {
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.multi {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 4px;
	}
	.multi .ctx-chip {
		cursor: pointer;
		border: 0;
	}
	.text {
		margin: 0;
		color: var(--text-2);
		display: -webkit-box;
		-webkit-line-clamp: 4;
		line-clamp: 4;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.html {
		margin: 0;
		max-height: 220px;
		overflow: auto;
		padding: 8px 10px;
		border-radius: 7px;
		background: var(--surface-2);
		font-size: 11px;
		line-height: 1.5;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.styles {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 5px 12px;
		margin: 0;
		font-size: 12px;
	}
	.styles dt {
		color: var(--text-3);
	}
	.styles dd {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}
	.styles dd .mono {
		font-size: 11.5px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.swatch {
		width: 12px;
		height: 12px;
		flex: none;
		border-radius: 3px;
		box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.15);
	}
	.layers {
		padding: 4px 0;
	}
	.pad {
		padding: 12px 14px;
	}
	.layer {
		display: flex;
		align-items: center;
		gap: 4px;
		height: 26px;
		padding-right: 10px;
		font: 11.5px var(--font-mono);
		color: var(--text-2);
		cursor: pointer;
		white-space: nowrap;
	}
	.layer:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.layer.sel {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.twisty {
		width: 16px;
		height: 16px;
		flex: none;
		display: grid;
		place-items: center;
		border: 0;
		padding: 0;
		background: none;
		color: var(--text-3);
		border-radius: 4px;
		cursor: pointer;
	}
	.twisty:hover {
		background: var(--surface-3);
	}
	.cls {
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.layer.sel .cls {
		color: inherit;
		opacity: 0.75;
	}
	.ln {
		color: var(--text-3);
		font-size: 10.5px;
	}
</style>
