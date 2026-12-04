<!-- Where older messages were folded into a summary (CX-4), with its undo (CX-6). -->
<script lang="ts">
	import { ChevronRight, FoldVertical, Undo2 } from '@lucide/svelte';
	import type { CompactionRow, UndoCheck } from '#lib/ipc/context.ts';
	import { renderMarkdown } from '#lib/studio/chat/markdown.ts';
	import { compactionRange, compactionTitle } from '#lib/studio/chat/context.ts';
	import { formatTokens } from '#lib/studio/chat/transcript.ts';

	interface Props {
		compaction: CompactionRow;
		/** The latest compaction: it can be undone. */
		latest: boolean;
		undo: UndoCheck | null;
		busy: boolean;
		onundo: () => void;
	}

	let { compaction: c, latest, undo, busy, onundo }: Props = $props();
	const fits = $derived(!undo || undo.compactionId !== c.id || undo.fits);
</script>

<div class="compacted" data-compaction={c.id}>
	<div class="row">
		<span class="icon-sm"><FoldVertical /></span>
		<b>{compactionTitle(c)}</b>
		<span class="mono xs">{compactionRange(c)}</span>
		<span class="spacer"></span>
		<span class="role-chip">Utility</span><span class="mono xs subtle truncate">{c.model}</span>
	</div>
	<span>
		Older messages above stay here for you but are no longer sent. The last {c.keptTurns} turn{c.keptTurns === 1 ? '' : 's'} stay word for word.
	</span>
	<details>
		<summary data-tip="What the model now gets instead of the dimmed messages above">Summary sent instead<span class="icon-sm chev"><ChevronRight /></span></summary>
		<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
		<div class="md summary">{@html renderMarkdown(c.summary)}</div>
	</details>
	{#if latest}
		<div class="row">
			<button class="btn ghost sm" disabled={busy || !fits} onclick={onundo} data-tip="Send the full history again instead of the summary"><span class="icon-sm"><Undo2 /></span>Undo compaction</button>
			{#if !fits && undo}
				<span class="xs subtle">The full history ({formatTokens(undo.tokens)} tokens) no longer fits this model's context window.</span>
			{/if}
		</div>
	{/if}
</div>

<style>
	summary {
		cursor: pointer;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		list-style: none;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	.chev {
		transition: transform 0.12s;
	}
	details[open] .chev {
		transform: rotate(90deg);
	}
	.summary {
		margin-top: 6px;
		color: var(--text);
	}
	b {
		color: var(--text);
	}
</style>
