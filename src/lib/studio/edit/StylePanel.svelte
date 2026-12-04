<!--
	Style, link and image editing for one selected element (requirements ME-2,
	ME-3). Changes show in the preview as you type and are written on Enter or
	when you leave the field: to the element's class rule when only this element
	uses it, otherwise (after asking) to the rule for all of them or to this
	element's style attribute. Values snap to the design system's tokens.
-->
<script lang="ts">
	import { Link2, Image as ImageIcon } from '@lucide/svelte';
	import type { EditResult, ElementEdit, ElementInfo, PreviewApi, StyleTargets } from '#lib/ipc/preview.ts';
	import type { Inspected } from '#lib/studio/inspect/inspection.svelte.ts';
	import { firstFamily, hexColor } from '#lib/studio/inspect/styles.ts';
	import StyleField from './StyleField.svelte';
	import { kindsFor, matchToken, normalizeValue, snapToken, type Token } from './tokens.ts';

	interface Props {
		api: PreviewApi;
		projectId: string;
		file: string;
		/** Page hash: targets are fetched again when it changes. */
		hash: string;
		el: ElementInfo;
		details: Inspected | null;
		tokens: Token[];
		/** Design system name, for the snap toggle. */
		dsName: string | null;
		/** Project files, offered when replacing an image or link. */
		files: { path: string }[];
		onLive: (selector: string, prop: string, value: string | null) => void;
		onEdit: (edit: ElementEdit) => Promise<EditResult | null>;
	}

	let { api, projectId, file, hash, el, details, tokens, dsName, files, onLive, onEdit }: Props = $props();

	const SNAP_KEY = 'kiln.snapTokens';
	let snap = $state(true);
	try {
		snap = localStorage.getItem(SNAP_KEY) !== '0';
	} catch {
		/* storage unavailable */
	}
	$effect(() => {
		try {
			localStorage.setItem(SNAP_KEY, snap ? '1' : '0');
		} catch {
			/* storage unavailable */
		}
	});

	let targets = $state<StyleTargets | null>(null);
	let refetch = $state(0);
	/** Where changes go for this element: chosen, or decided by the rule's reach. */
	let choice = $state<'rule' | 'inline' | null>(null);
	/** A change waiting for "all N / only this one". */
	let pending = $state<{ prop: string; value: string | null } | null>(null);

	$effect(() => {
		const id = el.id;
		void hash;
		void refetch;
		let live = true;
		api
			.styleTargets(projectId, file, id)
			.then((t) => live && (targets = t))
			.catch(() => live && (targets = null));
		return () => {
			live = false;
		};
	});
	// A different element: forget the choice.
	let choiceFor = '';
	$effect(() => {
		if (el.id !== choiceFor) {
			choiceFor = el.id;
			choice = null;
			pending = null;
		}
	});

	const rule = $derived(targets?.rule ?? null);
	const inline = $derived(new Map(targets?.inline ?? []));
	const ruleDecls = $derived(new Map(rule?.declarations ?? []));
	const attrs = $derived(new Map(targets?.attrs ?? []));
	/** Where a change goes when nothing else decides: a rule only this element uses. */
	const writeTo = $derived<'rule' | 'inline' | 'ask'>(choice ?? (!rule ? 'inline' : rule.count <= 1 ? 'rule' : 'ask'));

	const elSelector = $derived(`[data-od-id="${el.id}"]`);

	function targetFor(prop: string): 'rule' | 'inline' | 'ask' {
		// The style attribute already sets it: a rule change wouldn't show.
		if (inline.has(prop)) return 'inline';
		return writeTo;
	}

	/** The value as written in the target, else the computed one. */
	function declared(prop: string): string | undefined {
		if (inline.has(prop)) return inline.get(prop);
		if (rule && writeTo !== 'inline') return ruleDecls.get(prop);
		return undefined;
	}

	const styles = $derived(details?.styles ?? {});
	function sides(v: string | undefined): string[] {
		const p = (v ?? '').trim().split(/\s+/).filter(Boolean);
		const [t = '0px', r = t, b = t, l = r] = p;
		return [t, r, b, l];
	}
	const SIDES = ['top', 'right', 'bottom', 'left'] as const;
	const px = (v: string) => (/^-?[\d.]+px$/.test(v) ? `${Math.round(parseFloat(v) * 100) / 100}px` : v);

	function computed(prop: string): string {
		const s = styles as Record<string, string | undefined>;
		const m = /^(margin|padding)-(top|right|bottom|left)$/.exec(prop);
		if (m) return px(sides(s[m[1]])[SIDES.indexOf(m[2] as (typeof SIDES)[number])]);
		if (prop === 'border-width') return px((s.border ?? '0px').split(/\s+/)[0] ?? '0px');
		if (prop === 'font-family') return firstFamily(s['font-family'] ?? '');
		if (prop === 'color' || prop === 'background-color') {
			const v = s[prop] ?? '';
			return /rgba\(0, 0, 0, 0\)|transparent/.test(v) ? 'transparent' : hexColor(v);
		}
		if (prop === 'width' && details) return `${Math.round(details.rect.w)}px`;
		if (prop === 'height' && details) return `${Math.round(details.rect.h)}px`;
		return px(s[prop] ?? '');
	}

	const shown = (prop: string) => declared(prop) ?? computed(prop);

	function tokenOf(prop: string): string | null {
		const d = declared(prop);
		const t = matchToken(tokens, prop, d ?? (styles as Record<string, string | undefined>)[prop] ?? computed(prop));
		return t?.name ?? null;
	}
	function isRaw(prop: string): boolean {
		if (tokenOf(prop)) return false;
		const kinds = kindsFor(prop);
		if (!tokens.some((t) => kinds.includes(t.kind))) return false;
		const v = shown(prop).trim();
		return !!v && !/^(0|0px|auto|normal|none|transparent|inherit|initial)$/.test(v);
	}

	function live(prop: string, raw: string | null) {
		const target = targetFor(prop);
		const selector = target === 'rule' && rule ? rule.selector : elSelector;
		onLive(selector, prop, raw === null ? null : normalizeValue(prop, raw));
	}

	async function commit(prop: string, raw: string) {
		let value: string | null = raw.trim() ? normalizeValue(prop, raw) : null;
		if (value && snap && !value.startsWith('var(')) {
			const t = snapToken(tokens, prop, value);
			if (t) value = `var(--${t.name})`;
		}
		const target = targetFor(prop);
		if (target === 'ask') {
			pending = { prop, value };
			return;
		}
		await write(prop, value, target);
	}

	async function write(prop: string, value: string | null, target: 'rule' | 'inline') {
		const t = target === 'rule' && rule ? { kind: 'rule' as const, file: rule.file, selector: rule.selector } : { kind: 'inline' as const };
		await onEdit({ kind: 'setStyle', prop, value, target: t });
		refetch++;
	}

	async function answer(to: 'rule' | 'inline') {
		choice = to;
		const p = pending;
		pending = null;
		if (p) await write(p.prop, p.value, to);
	}

	function cancelPending() {
		if (pending) onLive(rule?.selector ?? elSelector, pending.prop, null);
		pending = null;
	}

	const colorTokens = $derived(tokens.filter((t) => t.kind === 'color').slice(0, 14));
	const fontTokens = $derived(tokens.filter((t) => t.kind === 'font'));
	const WEIGHTS = ['300', '400', '500', '600', '700', '800'];
	const imageFiles = $derived(files.filter((f) => /\.(png|jpe?g|gif|webp|avif|svg)$/i.test(f.path)).map((f) => f.path));
	const pageFiles = $derived(files.filter((f) => /\.html?$/i.test(f.path)).map((f) => f.path));

	async function setAttr(name: string, raw: string) {
		const value = raw.trim();
		if (value === (attrs.get(name) ?? '')) return;
		await onEdit({ kind: 'setAttr', name, value: value || null });
		refetch++;
	}

	function pickSwatch(prop: string, t: Token) {
		const value = `var(--${t.name})`;
		const target = targetFor(prop);
		if (target === 'ask') {
			live(prop, value);
			pending = { prop, value };
		} else void write(prop, value, target);
	}

	const field = (prop: string) => ({
		prop,
		value: shown(prop),
		token: tokenOf(prop),
		raw: isRaw(prop),
		onLive: (v: string | null) => live(prop, v),
		onCommit: (v: string) => void commit(prop, v)
	});
</script>

<div class="style-panel" data-testid="style-panel">
	{#if el.tag === 'a' || el.tag === 'img'}
		<div class="isec">
			<div class="isec-h">{el.tag === 'a' ? 'Link' : 'Image'}</div>
			{#if el.tag === 'a'}
				<label class="attr">
					<Link2 size={13} />
					<input
						class="input sm mono"
						aria-label="Link address"
						list="kiln-pages"
						value={attrs.get('href') ?? ''}
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
						onchange={(e) => setAttr('href', e.currentTarget.value)}
					/>
				</label>
				<datalist id="kiln-pages">{#each pageFiles as f (f)}<option value={f}></option>{/each}</datalist>
			{:else}
				<label class="attr">
					<ImageIcon size={13} />
					<input
						class="input sm mono"
						aria-label="Image source"
						list="kiln-images"
						value={attrs.get('src') ?? ''}
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
						onchange={(e) => setAttr('src', e.currentTarget.value)}
					/>
				</label>
				<datalist id="kiln-images">{#each imageFiles as f (f)}<option value={f}></option>{/each}</datalist>
				<label class="attr">
					<span class="xs subtle">Alt</span>
					<input
						class="input sm"
						aria-label="Image description"
						value={attrs.get('alt') ?? ''}
						onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
						onchange={(e) => setAttr('alt', e.currentTarget.value)}
					/>
				</label>
			{/if}
		</div>
	{/if}

	{#if pending && rule}
		<div class="callout info small ask" role="alertdialog" aria-label="Where to write the change">
			<div class="grow">
				<b>{rule.selector}</b> is used by {rule.count} elements on this page. Change all of them?
				<div class="row">
					<button class="btn primary sm" onclick={() => answer('rule')} data-tip="Write it to {rule.selector} in {rule.file}">All {rule.count}</button>
					<button class="btn sm" onclick={() => answer('inline')} data-tip="Write it to this element's style attribute">Only this one</button>
					<button class="btn ghost sm" onclick={cancelPending}>Cancel</button>
				</div>
			</div>
		</div>
	{/if}

	<div class="isec">
		<div class="isec-h">Typography</div>
		<div class="pgrid">
			<div class="prop full select-prop" data-prop="font-family">
				<span class="k">Aa</span>
				<select
					aria-label="Font"
					value={declared('font-family') ?? ''}
					onchange={(e) => void commit('font-family', e.currentTarget.value || shown('font-family'))}
				>
					<option value="">{computed('font-family') || 'Font'}</option>
					{#each fontTokens as t (t.name)}<option value="var(--{t.name})">{t.name} · {firstFamily(t.resolved)}</option>{/each}
				</select>
				{#if tokenOf('font-family')}<span class="token-tag">{tokenOf('font-family')}</span>{/if}
			</div>
			<StyleField label="Size" {...field('font-size')} />
			<div class="prop select-prop" data-prop="font-weight">
				<span class="k">Wt</span>
				<select aria-label="Weight" value={styles['font-weight'] ?? '400'} onchange={(e) => void commit('font-weight', e.currentTarget.value)}>
					{#each WEIGHTS as w (w)}<option value={w}>{w}</option>{/each}
					{#if styles['font-weight'] && !WEIGHTS.includes(styles['font-weight'])}<option value={styles['font-weight']}>{styles['font-weight']}</option>{/if}
				</select>
			</div>
			<StyleField label="LH" {...field('line-height')} />
			<StyleField label="LS" {...field('letter-spacing')} />
			<StyleField label="Text color" color full {...field('color')} />
		</div>
		{#if colorTokens.length}
			<div class="tokens" role="group" aria-label="Text color tokens">
				{#each colorTokens as t (t.name)}
					<button style:background={t.resolved} aria-label="Text color {t.name}" data-tip="--{t.name}" class:on={tokenOf('color') === t.name} onclick={() => pickSwatch('color', t)}></button>
				{/each}
			</div>
		{/if}
	</div>

	<div class="isec">
		<div class="isec-h">Fill & border</div>
		<div class="pgrid">
			<StyleField label="Background" color full {...field('background-color')} />
			<StyleField label="Radius" {...field('border-radius')} />
			<StyleField label="Border" {...field('border-width')} />
		</div>
		{#if colorTokens.length}
			<div class="tokens" role="group" aria-label="Background tokens">
				{#each colorTokens as t (t.name)}
					<button style:background={t.resolved} aria-label="Background {t.name}" data-tip="--{t.name}" class:on={tokenOf('background-color') === t.name} onclick={() => pickSwatch('background-color', t)}></button>
				{/each}
			</div>
		{/if}
	</div>

	<div class="isec">
		<div class="isec-h">Layout</div>
		<div class="pgrid">
			<StyleField label="W" {...field('width')} />
			<StyleField label="H" {...field('height')} />
		</div>
		<div class="boxm">
			<span class="lbl">margin</span>
			{#each SIDES as side (side)}
				{@const f = field(`margin-${side}`)}
				<span class="side {side}"><StyleField label="Margin {side}" {...f} /></span>
			{/each}
			<div class="pad">
				<span class="lbl">padding</span>
				{#each SIDES as side (side)}
					{@const f = field(`padding-${side}`)}
					<span class="side {side}"><StyleField label="Padding {side}" {...f} /></span>
				{/each}
				<div class="core">{details ? `${Math.round(details.rect.w)} × ${Math.round(details.rect.h)}` : '–'}</div>
			</div>
		</div>
	</div>

	<div class="isec">
		<div class="row small">
			<span class="muted grow">Write style changes to</span>
			<select
				class="select sm target"
				aria-label="Write style changes to"
				value={writeTo === 'ask' ? '' : writeTo}
				onchange={(e) => (choice = (e.currentTarget.value || null) as 'rule' | 'inline' | null)}
			>
				{#if rule}
					{#if rule.count > 1}<option value="">Ask each time</option>{/if}
					<option value="rule">{rule.selector} in {rule.file}{rule.count > 1 ? ` (all ${rule.count})` : ''}</option>
				{/if}
				<option value="inline">This element's style attribute</option>
			</select>
		</div>
		<label class="row small muted snap" data-tip="Values close to a design token are written as that token">
			<span class="switch"><input type="checkbox" bind:checked={snap} /><span></span></span>Snap values to {dsName ?? 'design'} tokens
		</label>
	</div>
</div>

<style>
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
		font-size: 11px;
		font-weight: 650;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--text-3);
	}
	.pgrid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 6px;
	}
	.prop.select-prop {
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
	.prop.full {
		grid-column: 1 / -1;
	}
	.prop .k {
		color: var(--text-3);
		font-size: 11px;
		flex: none;
		min-width: 14px;
	}
	.prop select {
		flex: 1;
		min-width: 0;
		border: 0;
		background: none;
		outline: none;
		font: 12px var(--font);
		color: var(--text);
		padding: 0;
		appearance: none;
		cursor: pointer;
	}
	.token-tag {
		font: 10.5px var(--font-mono);
		color: var(--accent);
		background: var(--accent-soft);
		padding: 1px 5px;
		border-radius: 4px;
		flex: none;
	}
	.tokens {
		display: flex;
		gap: 5px;
		flex-wrap: wrap;
	}
	.tokens button {
		width: 20px;
		height: 20px;
		border-radius: 5px;
		border: 0;
		cursor: pointer;
		box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.12);
	}
	.tokens button:hover,
	.tokens button.on {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.attr {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--text-3);
	}
	.attr input {
		flex: 1;
		min-width: 0;
	}
	.ask {
		padding: 10px 12px;
	}
	.ask .row {
		margin-top: 8px;
		gap: 6px;
	}
	.boxm {
		position: relative;
		border: 1px dashed var(--border-strong);
		border-radius: 8px;
		padding: 34px 8px;
		font: 10.5px var(--font-mono);
		color: var(--text-3);
		text-align: center;
	}
	.boxm .pad {
		border: 1px solid var(--border-strong);
		border-radius: 6px;
		padding: 34px 8px;
		background: var(--surface-2);
		position: relative;
	}
	.boxm .core {
		height: 22px;
		border-radius: 4px;
		background: var(--accent-soft);
		color: var(--accent);
		display: grid;
		place-items: center;
	}
	.boxm .lbl {
		position: absolute;
		top: 3px;
		left: 6px;
		font-size: 9.5px;
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
	.side {
		position: absolute;
		width: 74px;
	}
	.side :global(.prop) {
		height: 24px;
		padding: 0 4px;
		background: var(--surface);
	}
	.side :global(.prop .k) {
		display: none;
	}
	.side :global(.token-tag),
	.side :global(.badge) {
		display: none;
	}
	.side :global(.prop .v) {
		text-align: center;
		font-size: 11px;
	}
	.side.top {
		top: 4px;
		left: 50%;
		margin-left: -37px;
	}
	.side.bottom {
		bottom: 4px;
		left: 50%;
		margin-left: -37px;
	}
	.side.left {
		left: 2px;
		top: 50%;
		margin-top: -12px;
		width: 52px;
	}
	.side.right {
		right: 2px;
		top: 50%;
		margin-top: -12px;
		width: 52px;
	}
	.pad .side.left,
	.pad .side.right {
		width: 48px;
	}
	.pad > .core {
		margin: 0 48px;
	}
	.boxm > .pad {
		margin: 0 50px;
	}
	.target {
		width: auto;
		max-width: 60%;
		height: 26px;
		font-size: 12px;
	}
	.snap {
		cursor: pointer;
		gap: 8px;
	}
</style>
