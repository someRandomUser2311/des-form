<script lang="ts">
	/** A comment pinned to a moment of a track (AN-15): write one, or act on one. */
	import { Check, Sparkles, X } from '@lucide/svelte';
	import type { Comment } from '#lib/ipc/comments.ts';
	import { ago } from '#lib/studio/comments/comments.svelte.ts';

	interface Props {
		/** A new comment (its number, selector and time), or an existing one. */
		pop: { kind: 'new'; n: number; selector: string; at: number } | { kind: 'existing'; comment: Comment };
		x: number;
		y: number;
		running: boolean;
		onSave: (body: string) => Promise<void>;
		onResolve: () => void;
		onAttach: () => void;
		onSend: () => void;
		onClose: () => void;
	}
	let { pop, x, y, running, onSave, onResolve, onAttach, onSend, onClose }: Props = $props();

	let body = $state('');
	let saving = $state(false);
	let el: HTMLDivElement | undefined = $state();

	const n = $derived(pop.kind === 'new' ? pop.n : pop.comment.n);
	const selector = $derived(pop.kind === 'new' ? pop.selector : (pop.comment.motion?.selector ?? ''));
	const at = $derived(pop.kind === 'new' ? pop.at : (pop.comment.motion?.at ?? 0));
	const left = $derived(Math.max(8, Math.min(window.innerWidth - 310, x - 10)));
	const top = $derived(Math.max(56, y - 230));

	async function save() {
		if (!body.trim() || saving) return;
		saving = true;
		try {
			await onSave(body.trim());
		} finally {
			saving = false;
		}
	}

	$effect(() => {
		if (pop.kind === 'new') queueMicrotask(() => el?.querySelector('textarea')?.focus());
	});

	function onDown(e: PointerEvent) {
		const t = e.target as HTMLElement;
		if (el && !el.contains(t) && !t.closest('.cmark')) onClose();
	}
</script>

<svelte:window onpointerdown={onDown} />

<div class="cpop" bind:this={el} style:left="{left}px" style:top="{top}px" role="dialog" aria-label="Comment {n} at {at.toFixed(2)}s" data-testid="time-comment">
	<div class="cpop-head">
		<span class="cnum">{n}</span>
		<span class="ctx-chip mono">{selector}</span>
		<span class="badge comment">@ {at.toFixed(2)}s</span>
		<span class="spacer"></span>
		<button class="btn ghost icon sm" aria-label="Close" onclick={onClose}><X /></button>
	</div>
	{#if pop.kind === 'new'}
		<div class="cpop-body">
			<textarea
				class="textarea"
				rows="3"
				aria-label="Comment"
				bind:value={body}
				placeholder="What should change at this moment? The agent gets this note, the track's spec and frames around {at.toFixed(2)}s."
				onkeydown={(e) => {
					if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void save();
					if (e.key === 'Escape') onClose();
				}}
			></textarea>
		</div>
		<div class="cpop-foot">
			<button class="btn ghost sm" onclick={onClose}>Cancel</button>
			<span class="spacer"></span>
			<button class="btn primary sm" disabled={!body.trim() || saving} onclick={save}>Pin comment</button>
		</div>
	{:else}
		{@const c = pop.comment}
		<div class="cpop-body">
			<div class="row small"><b>You</b><span class="subtle xs">{ago(c.createdAt)}</span>{#if c.status !== 'open'}<span class="badge xs">{c.status}</span>{/if}</div>
			<p class="text">{c.body}</p>
			{#if c.note}<p class="xs subtle">{c.note}</p>{/if}
			<p class="xs subtle">The playhead is at {at.toFixed(2)}s so you can see the moment.</p>
		</div>
		<div class="cpop-foot">
			{#if c.status === 'open' || c.status === 'review'}
				<button class="btn ghost sm" onclick={onResolve}><span class="icon-sm"><Check /></span>Resolve</button>
				<span class="spacer"></span>
				<button class="btn sm" onclick={onAttach}>Add to chat</button>
				<button class="btn primary sm" disabled={running} onclick={onSend}><span class="icon-sm"><Sparkles /></span>Send</button>
			{:else}
				<span class="spacer"></span>
				<button class="btn sm" onclick={onClose}>Close</button>
			{/if}
		</div>
	{/if}
</div>

<style>
	.cpop {
		position: fixed;
		width: 300px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 12px;
		box-shadow: var(--shadow-lg);
		z-index: 50;
	}
	.cpop-head {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 10px 10px 6px 12px;
	}
	.cpop-body {
		padding: 0 12px 10px;
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.cpop-foot {
		display: flex;
		gap: 6px;
		justify-content: flex-end;
		padding: 8px 10px;
		border-top: 1px solid var(--border);
	}
	.cnum {
		width: 22px;
		height: 22px;
		border-radius: 50% 50% 50% 3px;
		background: var(--comment);
		color: #fff;
		display: grid;
		place-items: center;
		font: 700 10.5px var(--font);
		flex: none;
	}
	.ctx-chip {
		max-width: 130px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.text {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
</style>
