<!--
	The Inspector's Comments tab: every comment on the project, filtered by
	status, with checkboxes to send some or all open ones to the agent.
-->
<script lang="ts">
	import { MessageSquareDashed, Sparkles } from '@lucide/svelte';
	import type { Comment } from '#lib/ipc/comments.ts';
	import { ago, type CommentFilter, type Comments } from './comments.svelte.ts';

	interface Props {
		comments: Comments;
		/** The agent is busy: nothing can be sent. */
		running: boolean;
		/** Page shown in the preview (pins are shown for its comments). */
		file: string;
		onSelect: (c: Comment) => void;
		onAttach: (ids: string[]) => void;
		onSend: (ids: string[]) => void;
	}

	let { comments, running, file, onSelect, onAttach, onSend }: Props = $props();

	const FILTERS: [CommentFilter, string][] = [
		['open', 'Open'],
		['sent', 'Sent'],
		['resolved', 'Resolved'],
		['all', 'All']
	];

	const count = $derived(comments.open.length);
	const targets = $derived(comments.checked.length ? comments.checked : comments.open.map((c) => c.id));

	const BADGE: Record<string, [string, string] | undefined> = {
		sent: ['accent', 'Sent · agent working'],
		resolved: ['success', 'Resolved'],
		review: ['warning', 'Needs review'],
		orphaned: ['', 'Element removed']
	};
</script>

<div class="cpanel" role="tabpanel" aria-label="Comments">
	<div class="cfilter">
		<div class="seg sm" role="radiogroup" aria-label="Show comments">
			{#each FILTERS as [f, label] (f)}
				<button role="radio" aria-checked={comments.filter === f} class:on={comments.filter === f} onclick={() => (comments.filter = f)}>{label}</button>
			{/each}
		</div>
	</div>
	<div class="clist">
		{#each comments.shown as c (c.id)}
			{@const t = c.targets.find((x) => x.elementId) ?? c.targets[0]}
			{@const badge = BADGE[c.status]}
			{@const sendable = c.status === 'open' || c.status === 'review'}
			<div class="citem" data-testid="comment-item" data-n={c.n}>
				{#if sendable}
					<input
						type="checkbox"
						class="ck"
						aria-label="Choose comment {c.n}"
						checked={comments.checked.includes(c.id)}
						onchange={() => comments.toggleChecked(c.id)}
					/>
				{/if}
				<span class="cnum {c.status}">{c.n}</span>
				<button class="cbody" onclick={() => onSelect(c)} data-tip={c.motion ? 'Show this moment on the timeline' : t?.elementId && c.file === file ? 'Select its element' : c.file !== file ? `On ${c.file}` : 'Its element is gone'}>
					<span class="row chead">
						{#if c.motion}<span class="ctx-chip"><span>{c.motion.selector}</span></span><span class="badge comment xs">@ {c.motion.at.toFixed(2)}s</span>
						{:else if t}<span class="ctx-chip" class:rt={t.runtime}><span>{t.label}</span></span>{/if}
						{#if c.targets.length > 1}<span class="xs subtle">+{c.targets.length - 1}</span>{/if}
						{#if t?.line}<span class="xs subtle mono">{c.file === file ? '' : c.file}:{t.line}</span>{/if}
						<span class="spacer"></span>
						<span class="xs subtle">{ago(c.createdAt)}</span>
					</span>
					{#if c.quote}<span class="xs muted quote">“{c.quote}”</span>{/if}
					<span class="small text">{c.body}</span>
					{#if badge}<span><span class="badge {badge[0]} xs">{badge[1]}</span></span>{/if}
					{#if c.note && c.status !== 'resolved'}<span class="xs subtle">{c.note}</span>{/if}
				</button>
			</div>
		{:else}
			<div class="empty">
				<div class="empty-icon"><MessageSquareDashed /></div>
				<b>No {comments.filter === 'all' ? '' : `${FILTERS.find((f) => f[0] === comments.filter)?.[1].toLowerCase()} `}comments</b>
				<p class="small">Press <span class="kbd">C</span> and click an element in the preview.</p>
			</div>
		{/each}
	</div>
	<div class="cfoot">
		<label class="check small muted" data-tip="Sent only to models that read images">
			<input type="checkbox" bind:checked={comments.shots} />Attach element screenshots
		</label>
		<div class="row">
			<span class="small muted grow" data-testid="comment-count">{comments.checked.length ? `${comments.checked.length} selected` : `${count} open`}</span>
			<button class="btn sm" disabled={!targets.length} onclick={() => onAttach(targets)} data-tip="Attach them to your next message">Add to chat</button>
			<button class="btn primary sm" disabled={!targets.length || running} onclick={() => onSend(targets)} data-tip={comments.checked.length ? 'Send the chosen comments to the agent' : 'Send every open comment to the agent'}
				><Sparkles size={14} />Send to agent</button
			>
		</div>
	</div>
</div>

<style>
	.cpanel {
		display: flex;
		flex-direction: column;
		min-height: 0;
		flex: 1;
	}
	.cfilter {
		padding: 10px 12px;
		border-bottom: 1px solid var(--border);
	}
	.clist {
		flex: 1;
		min-height: 0;
		overflow: auto;
	}
	.citem {
		display: flex;
		gap: 10px;
		padding: 12px 14px;
		border-bottom: 1px solid var(--border);
		align-items: flex-start;
	}
	.citem:hover {
		background: var(--surface-2);
	}
	.ck {
		margin-top: 4px;
		accent-color: var(--accent);
	}
	.cbody {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
		text-align: left;
		border: 0;
		background: none;
		padding: 0;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	.chead {
		gap: 6px;
		min-width: 0;
	}
	.chead .ctx-chip {
		height: 19px;
		min-width: 0;
	}
	.text {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.quote {
		border-left: 2px solid var(--comment);
		padding-left: 6px;
	}
	.cfoot {
		padding: 10px 12px;
		border-top: 1px solid var(--border);
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.empty {
		padding: 32px 20px;
		text-align: center;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		color: var(--text-2);
	}
	.empty b {
		color: var(--text);
	}
	.empty-icon {
		color: var(--text-3);
	}
</style>
