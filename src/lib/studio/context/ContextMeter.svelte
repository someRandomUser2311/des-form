<!--
	How full the next request is (requirements CX-1…CX-3): a ring and a
	percentage of the acting model's window; click for the breakdown, the
	auto-compact threshold and "Compact now".
-->
<script lang="ts">
	import { FoldVertical, Settings2 } from '@lucide/svelte';
	import type { ContextInfo } from '#lib/ipc/context.ts';
	import { roleClass, roleName } from '#lib/ipc/roles.ts';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { meterLevel, parts, percentLabel } from '#lib/studio/chat/context.ts';
	import { formatTokens } from '#lib/studio/chat/transcript.ts';

	interface Props {
		info: ContextInfo | null;
		compacting: boolean;
		disabled?: boolean;
		oncompact: () => void;
	}

	let { info, compacting, disabled = false, oncompact }: Props = $props();
	let anchor = $state<DOMRect | null>(null);

	const pct = $derived(info?.percent ?? 0);
	const level = $derived(meterLevel(pct));
	const rows = $derived(info ? parts(info) : []);
	const bar = (n: number) => (info ? `${Math.min(100, (n / info.window) * 100)}%` : '0');
	const tip = $derived(
		info
			? `${formatTokens(info.used)} of ${formatTokens(info.window)} tokens · ${roleName(info.role)} · ${info.model?.name ?? ''}`
			: 'Context used by the next request'
	);

	function toggle(e: MouseEvent) {
		anchor = anchor ? null : (e.currentTarget as HTMLElement).getBoundingClientRect();
	}
</script>

<button
	class="ctx-meter {level === 'ok' ? '' : level}"
	aria-label="Context used by the next request: {percentLabel(pct)}"
	aria-expanded={!!anchor}
	data-tour="studio.meter"
	data-tip="{tip} · click for the breakdown"
	disabled={disabled || !info}
	onclick={toggle}
>
	<span class="ring" style:--p={Math.min(pct, 100)}></span><span class="pct">{info ? percentLabel(pct) : '–'}</span>
</button>

<PopMenu {anchor} alignRight width={344} onclose={() => (anchor = null)}>
	{#if info}
		<div class="ctx-body" aria-label="Context breakdown">
			<b>Context for the next request</b>
			<div class="head-row small">
				<span class="mono">{formatTokens(info.used)} / {formatTokens(info.window)}</span>
				<span class="muted">· {percentLabel(pct)} of</span>
				<span class="role-chip {roleClass(info.role)}">{roleName(info.role)}</span>
				<span class="muted mono xs truncate">{info.model?.name}</span>
			</div>
			<div class="ctx-bar" aria-hidden="true">
				{#each rows as r (r.key)}<span style:width={bar(r.tokens)} style:background={r.color}></span>{/each}
				<span style:width={bar(info.parts.reserve)} class="reserve"></span>
			</div>
			{#each rows as r (r.key)}
				<div class="ctx-row"><span class="sw" style:background={r.color}></span><span class="grow">{r.label}</span><span class="v">{formatTokens(r.tokens)}</span></div>
			{/each}
			<div class="ctx-row"><span class="sw reserve"></span><span class="grow">Reserved for the reply</span><span class="v">{formatTokens(info.parts.reserve)}</span></div>
			<p class="xs subtle note">
				{info.exact ? "Counted with the model's tokenizer" : 'Estimated for this model family'}{info.calibrated
					? ', corrected with the usage the provider reported in this chat.'
					: '.'}
				{#if !info.windowKnown}The model has no context window set, so 128k is assumed.{/if}
				{#each info.others as o (o.role)}
					The same tokens are {percentLabel(o.percent ?? 0)} of the {roleName(o.role)}'s window ({o.model}).
				{/each}
			</p>
			<div class="foot">
				<span class="xs muted grow">
					{info.settings.autoCompact ? `Auto-compact at ${info.settings.compactAt}%` : 'Auto-compact is off'} ·
					<a href="/settings#agent" data-tip="Change the threshold and turns kept"><Settings2 size={11} />Settings</a>
				</span>
				<button class="btn sm" disabled={!info.compactable || compacting} onclick={oncompact} data-tip={info.compactable ? `Summarise older turns with ${info.utilityModel ?? 'the Utility model'} to free up room` : 'Nothing to compact yet: the chat needs at least two turns'}>
					<FoldVertical size={14} />Compact now
				</button>
			</div>
		</div>
	{/if}
</PopMenu>

<style>
	.ctx-meter:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.pct {
		min-width: 24px;
		text-align: left;
	}
	.ctx-body {
		padding: 8px 8px 4px;
		cursor: default;
	}
	.head-row {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-top: 4px;
		min-width: 0;
	}
	.reserve {
		background: var(--surface-3);
	}
	.note {
		margin: 8px 0 0;
		line-height: 1.45;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-top: 10px;
	}
	/* Undo the menu's full-width rows for the footer's inline link and button. */
	.foot a {
		display: inline-flex;
		width: auto;
		padding: 0;
		gap: 3px;
		color: var(--accent);
	}
	.foot a:hover {
		background: none;
		text-decoration: underline;
	}
	.foot .btn {
		width: auto;
		flex: none;
		border: 1px solid var(--border);
		padding: 0 10px;
	}
	.grow {
		flex: 1;
		min-width: 0;
	}
</style>
