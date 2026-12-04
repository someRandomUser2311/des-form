<!--
	One style value in the style panel. While it has focus it keeps what the user
	types (the live preview changes the computed value underneath); Enter or
	leaving the field writes it, Escape takes it back.
-->
<script lang="ts">
	import { colorHex } from './tokens.ts';

	interface Props {
		label: string;
		/** CSS property, for the accessible name and tests. */
		prop: string;
		value: string;
		/** Token the value uses or matches. */
		token?: string | null;
		/** The value is not a design token (and tokens of its kind exist). */
		raw?: boolean;
		color?: boolean;
		full?: boolean;
		disabled?: boolean;
		onLive: (value: string | null) => void;
		onCommit: (value: string) => void;
	}

	let { label, prop, value, token = null, raw = false, color = false, full = false, disabled = false, onLive, onCommit }: Props = $props();

	let focused = $state(false);
	let draft = $state('');
	let cancelled = false;

	$effect(() => {
		if (!focused) draft = value;
	});

	function focus() {
		focused = true;
		cancelled = false;
		draft = value;
	}

	function blur() {
		focused = false;
		if (cancelled) return;
		if (draft.trim() !== value.trim()) onCommit(draft);
		else onLive(null);
	}

	function keydown(e: KeyboardEvent) {
		const el = e.currentTarget as HTMLInputElement;
		if (e.key === 'Enter') {
			e.preventDefault();
			el.blur();
		} else if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			cancelled = true;
			draft = value;
			onLive(null);
			el.blur();
		}
	}

	const hex = $derived(colorHex(value) ?? '#000000');
</script>

<div class="prop" class:full class:disabled data-prop={prop}>
	{#if color}
		<input
			type="color"
			value={hex}
			aria-label="{label} picker"
			{disabled}
			oninput={(e) => onLive(e.currentTarget.value)}
			onchange={(e) => onCommit(e.currentTarget.value)}
		/>
	{:else}
		<span class="k">{label}</span>
	{/if}
	<input
		class="v"
		aria-label={label}
		spellcheck="false"
		autocomplete="off"
		{disabled}
		bind:value={draft}
		onfocus={focus}
		onblur={blur}
		onkeydown={keydown}
		oninput={() => onLive(draft.trim() || null)}
	/>
	{#if token}
		<span class="token-tag" data-tip="Design token --{token}">{token}</span>
	{:else if raw}
		<span class="badge warning xs" data-tip="Not a design token; with snapping on, a value close to a token becomes that token">raw</span>
	{/if}
</div>

<style>
	.prop {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 8px;
		border-radius: 6px;
		background: var(--surface-2);
		border: 1px solid transparent;
		font-size: 12px;
		min-width: 0;
	}
	.prop:focus-within {
		border-color: var(--accent);
		background: var(--surface);
	}
	.prop.full {
		grid-column: 1 / -1;
	}
	.prop.disabled {
		opacity: 0.6;
	}
	.k {
		color: var(--text-3);
		font-size: 11px;
		flex: none;
		min-width: 14px;
	}
	.v {
		flex: 1;
		min-width: 0;
		border: 0;
		background: none;
		outline: none;
		font: 12px var(--font-mono);
		color: var(--text);
		padding: 0;
	}
	input[type='color'] {
		flex: none;
		width: 18px;
		height: 18px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		overflow: hidden;
		cursor: pointer;
		background: none;
	}
	input[type='color']::-webkit-color-swatch-wrapper {
		padding: 0;
	}
	input[type='color']::-webkit-color-swatch {
		border: 0;
		border-radius: 4px;
	}
	.token-tag {
		font: 10.5px var(--font-mono);
		color: var(--accent);
		background: var(--accent-soft);
		padding: 1px 5px;
		border-radius: 4px;
		flex: none;
		max-width: 50%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
