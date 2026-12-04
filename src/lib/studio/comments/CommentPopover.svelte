<!--
	Comment popover on the canvas: write a new comment on the selected
	elements, or read one from its pin (resolve, add to chat, send, delete).
-->
<script lang="ts">
	import { Check, MessageSquarePlus, Sparkles, Trash2, X } from '@lucide/svelte';
	import type { Comment } from '#lib/ipc/comments.ts';
	import { ago } from './comments.svelte.ts';

	interface Props {
		left: number;
		top: number;
		/** New comment: the next number, the elements' labels, where they are. */
		next?: { n: number; labels: string[]; where: string | null; runtime: boolean; quote: string | null };
		/** Existing comment. */
		comment?: Comment;
		busy?: boolean;
		onClose: () => void;
		onSave?: (body: string, addToChat: boolean) => void;
		onResolve?: () => void;
		onReopen?: () => void;
		onAttach?: () => void;
		onSend?: () => void;
		onDelete?: () => void;
	}

	let { left, top, next, comment, busy = false, onClose, onSave, onResolve, onReopen, onAttach, onSend, onDelete }: Props = $props();

	let body = $state('');
	let area: HTMLTextAreaElement | undefined = $state();
	$effect(() => {
		if (area) queueMicrotask(() => area?.focus());
	});

	function save(addToChat: boolean) {
		if (!body.trim() || busy) return;
		onSave?.(body.trim(), addToChat);
	}

	function keydown(e: KeyboardEvent) {
		e.stopPropagation();
		if (e.key === 'Escape') {
			e.preventDefault();
			onClose();
		} else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
			e.preventDefault();
			save(e.shiftKey);
		}
	}

	const labels = $derived(comment ? comment.targets.map((t) => t.label) : (next?.labels ?? []));
	const sendable = $derived(comment && (comment.status === 'open' || comment.status === 'review'));
</script>

<div class="cpop" role="dialog" aria-label={comment ? `Comment ${comment.n}` : 'New comment'} style:left="{left}px" style:top="{top}px" tabindex="-1" onkeydown={keydown}>
	<div class="cpop-head">
		<span class="cnum {comment?.status ?? ''}">{comment?.n ?? next?.n}</span>
		<div class="chips">
			{#each labels as l, i (i)}
				<span class="ctx-chip">{l}</span>
			{/each}
		</div>
		<button class="btn ghost icon sm" aria-label="Close" data-tip="Close  Esc" onclick={onClose}><X /></button>
	</div>
	{#if comment}
		<div class="cpop-body">
			<div class="row xs subtle"><b class="you">You</b>{ago(comment.createdAt)}</div>
			{#if comment.quote}<blockquote class="small muted">“{comment.quote}”</blockquote>{/if}
			<p class="small text">{comment.body}</p>
			{#if comment.note}<span class="xs note {comment.status}">{comment.note}</span>{/if}
		</div>
		<div class="cpop-foot">
			<button class="btn ghost icon sm" aria-label="Delete comment" data-tip="Delete this comment" onclick={onDelete}><Trash2 /></button>
			{#if comment.status === 'resolved' || comment.status === 'orphaned'}
				<span class="spacer"></span>
				<button class="btn sm" onclick={onReopen} data-tip="Open it again">Reopen</button>
			{:else}
				<button class="btn ghost sm" onclick={onResolve} data-tip="Mark as done without the agent"><span class="icon-sm"><Check /></span>Resolve</button>
				<span class="spacer"></span>
				{#if sendable}
					<button class="btn sm" onclick={onAttach} data-tip="Attach it to your next message">Add to chat</button>
					<button class="btn primary sm" disabled={busy} onclick={onSend} data-tip="Send it to the agent now"><span class="icon-sm"><Sparkles /></span>Send</button>
				{/if}
			{/if}
		</div>
	{:else if next}
		<div class="cpop-body">
			{#if next.quote}<blockquote class="small muted">“{next.quote}”</blockquote>{/if}
			<textarea
				bind:this={area}
				bind:value={body}
				class="textarea"
				aria-label="Comment"
				placeholder="What should change here? The agent gets this note plus the element's code, styles and a screenshot."
			></textarea>
			{#if next.runtime}
				<span class="xs warn">No source line: sent with a selector and an HTML snapshot.</span>
			{:else if next.where}
				<span class="xs subtle mono">{next.where}</span>
			{/if}
		</div>
		<div class="cpop-foot">
			<button class="btn ghost sm" onclick={onClose}>Cancel</button>
			<span class="spacer"></span>
			<button class="btn sm" disabled={!body.trim() || busy} onclick={() => save(false)} data-tip="Save the comment  ⌘↵">Save</button>
			<button class="btn primary sm" disabled={!body.trim() || busy} onclick={() => save(true)} data-tip="Save it and attach it to your next message  ⇧⌘↵"
				><span class="icon-sm"><MessageSquarePlus /></span>Save & add to chat</button
			>
		</div>
	{/if}
</div>

<style>
	.cpop {
		position: absolute;
		pointer-events: auto;
		width: 290px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 12px;
		box-shadow: var(--shadow-lg);
		z-index: 8;
		outline: none;
	}
	.cpop-head {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 10px 10px 6px 12px;
	}
	.chips {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
	}
	.cpop-body {
		padding: 0 12px 10px;
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.cpop textarea {
		min-height: 64px;
		resize: vertical;
	}
	.cpop-foot {
		display: flex;
		gap: 6px;
		align-items: center;
		padding: 8px 10px;
		border-top: 1px solid var(--border);
	}
	.text {
		margin: 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.you {
		color: var(--text);
		margin-right: 6px;
	}
	blockquote {
		margin: 0;
		padding-left: 8px;
		border-left: 2px solid var(--comment);
	}
	.warn,
	.note.review {
		color: var(--warning);
	}
	.note {
		color: var(--text-3);
	}
</style>
