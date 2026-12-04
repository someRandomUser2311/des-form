<script lang="ts">
	/**
	 * A design system's overview, drawn from its tokens: colors, type, spacing,
	 * radius and a few components. Every value comes from a CSS variable set on
	 * the wrapper, so it shows exactly what tokens.css defines.
	 */
	import type { Token } from '#lib/ipc/library.ts';
	import { groupTokens, px, shortName, tokenStyle } from './ds.ts';

	let { tokens }: { tokens: Token[] } = $props();

	const g = $derived(groupTokens(tokens));
	const style = $derived(tokenStyle(tokens));
	const fontOf = (name: string) => g.fonts.find((f) => f.name === name)?.value;
	const TYPE = ['--text-4xl', '--text-3xl', '--text-2xl', '--text-xl', '--text-lg', '--text-base', '--text-sm', '--text-xs'];
	const typeScale = $derived(TYPE.filter((n) => g.text.some((t) => t.name === n)));
</script>

<div class="spec-root" {style} data-testid="specimen">
	<section>
		<div class="section-title"><h3>Color</h3><span class="subtle small">Semantic tokens from tokens.css</span></div>
		{#if g.colors.length}
			<div class="tok-grid">
				{#each g.colors as c (c.name)}
					<div class="tok" data-token={c.name}>
						<span class="sw" style:background="var({c.name})"></span>
						<div class="grow min0">
							<div class="small name">{shortName(c.name, '--color-')}</div>
							<div class="mono val truncate" title={c.value}>{c.value}</div>
						</div>
					</div>
				{/each}
			</div>
		{:else}
			<p class="small muted">No <code>--color-*</code> tokens.</p>
		{/if}
	</section>

	<section>
		<div class="section-title">
			<h3>Typography</h3>
			<span class="subtle small truncate">{fontOf('--font-display') ?? 'Display'} · {fontOf('--font-body') ?? 'Body'}</span>
		</div>
		<div class="frame sys">
			<div class="display">Clear design, made quickly.</div>
			{#each typeScale as n (n)}
				<div class="type-row">
					<span class="mono lbl">{shortName(n, '--text-')}</span>
					<span class="sample" style:font-size="var({n})" style:font-family={n === '--text-4xl' || n === '--text-3xl' ? 'var(--font-display)' : 'var(--font-body)'}>The quick brown fox jumps over the lazy dog</span>
				</div>
			{/each}
			{#if fontOf('--font-mono')}
				<div class="type-row"><span class="mono lbl">mono</span><span class="sample code-sample">const tokens = await read('tokens.css');</span></div>
			{/if}
		</div>
	</section>

	<div class="grid c2">
		<section>
			<div class="section-title"><h3>Spacing</h3></div>
			<div class="card card-pad">
				<div class="scale-row">
					{#each g.space as s (s.name)}
						{@const v = px(s.value)}
						<div class="space-bar"><span class="bar" style:height="{Math.max(2, Math.min(v ?? 8, 96))}px"></span>{shortName(s.name, '--space-')}</div>
					{/each}
				</div>
			</div>
		</section>
		<section>
			<div class="section-title"><h3>Radius</h3></div>
			<div class="card card-pad">
				<div class="scale-row">
					{#each g.radius as r (r.name)}
						<div class="space-bar"><span class="radius-box" style:border-radius="var({r.name})"></span>{shortName(r.name, '--radius-')}</div>
					{/each}
				</div>
			</div>
		</section>
	</div>

	<section>
		<div class="section-title"><h3>Components</h3><span class="subtle small">Rendered with this system's tokens</span></div>
		<div class="frame sys comps">
			<div class="col">
				<div class="row wrap">
					<button class="s-btn primary" type="button">Get started</button>
					<button class="s-btn secondary" type="button">Learn more</button>
					<button class="s-btn ghost" type="button">Cancel</button>
				</div>
				<label class="s-field">
					<span class="s-label">Email</span>
					<input class="s-input" placeholder="you@example.com" />
					<span class="s-hint">We'll send a sign-in link.</span>
				</label>
				<div class="row wrap">
					<span class="s-badge accent">New</span>
					<span class="s-badge success">Paid</span>
					<span class="s-badge warning">Pending</span>
					<span class="s-badge danger">Overdue</span>
				</div>
			</div>
			<div class="col">
				<div class="s-card">
					<b>Weekly report</b>
					<p>Revenue is up 12% on last week, led by renewals.</p>
					<button class="s-btn primary sm" type="button">Open report</button>
				</div>
				<div class="s-alert">Your trial ends in 3 days. Add a payment method to keep your projects.</div>
			</div>
		</div>
	</section>
</div>

<style>
	.spec-root {
		display: flex;
		flex-direction: column;
		gap: 28px;
	}
	.section-title {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0 0 10px;
	}
	.section-title h3 {
		font-size: 13px;
	}
	.tok-grid {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 10px;
	}
	.tok {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		background: var(--surface);
	}
	.tok .sw {
		width: 38px;
		height: 38px;
		border-radius: 8px;
		box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.1);
		flex: none;
	}
	.tok .val {
		font-size: 11px;
		color: var(--text-3);
	}
	.tok .name {
		font-weight: 550;
	}
	.min0 {
		min-width: 0;
	}
	/* The specimen frames use the system's own surface and text. */
	.frame {
		border-radius: var(--r-lg);
		border: 1px solid var(--border);
		padding: 22px 24px;
		overflow: hidden;
	}
	.sys {
		background: var(--color-bg, #fff);
		color: var(--color-text, #111);
		font-family: var(--font-body, system-ui);
	}
	.display {
		font-family: var(--font-display, inherit);
		font-weight: var(--display-weight, 600);
		letter-spacing: var(--display-tracking, 0);
		font-size: var(--text-4xl, 40px);
		line-height: var(--leading-tight, 1.1);
		margin-bottom: 14px;
	}
	.type-row {
		display: grid;
		grid-template-columns: 90px 1fr;
		align-items: baseline;
		gap: 16px;
		padding: 8px 0;
		border-bottom: 1px dashed rgba(127, 127, 127, 0.25);
		overflow: hidden;
	}
	.type-row:last-child {
		border-bottom: 0;
	}
	.lbl {
		font-size: 11px;
		opacity: 0.6;
	}
	.sample {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		line-height: 1.3;
	}
	.code-sample {
		font-family: var(--font-mono, monospace);
		font-size: 13px;
	}
	.scale-row {
		display: flex;
		align-items: flex-end;
		gap: 14px;
		flex-wrap: wrap;
	}
	.space-bar {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		font-size: 11px;
		color: var(--text-3);
	}
	.space-bar .bar {
		display: block;
		width: 20px;
		background: var(--accent-soft);
		border: 1px solid var(--accent);
		border-radius: 3px;
	}
	.radius-box {
		display: block;
		width: 52px;
		height: 52px;
		background: var(--surface-2);
		border: 1px solid var(--border-strong);
	}
	.comps {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 22px;
		align-items: start;
	}
	.col {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}
	.wrap {
		flex-wrap: wrap;
		gap: 8px;
	}
	.s-btn {
		font: 600 var(--text-sm, 14px) / 1 var(--font-body, inherit);
		padding: var(--space-3, 10px) var(--space-4, 16px);
		border-radius: var(--radius-pill, 999px);
		border: 1px solid transparent;
		cursor: default;
	}
	.s-btn.sm {
		padding: var(--space-2, 8px) var(--space-3, 12px);
		align-self: flex-start;
	}
	.s-btn.primary {
		background: var(--color-accent, #2563eb);
		color: var(--color-accent-contrast, #fff);
	}
	.s-btn.secondary {
		background: var(--color-surface-2, #f1f1f1);
		color: var(--color-text, #111);
	}
	.s-btn.ghost {
		background: transparent;
		color: var(--color-text, #111);
		border-color: var(--color-border, #ddd);
	}
	.s-field {
		display: flex;
		flex-direction: column;
		gap: var(--space-1, 4px);
	}
	.s-label {
		font-size: var(--text-sm, 14px);
		font-weight: 600;
	}
	.s-input {
		font: var(--text-base, 16px) var(--font-body, inherit);
		padding: var(--space-2, 8px) var(--space-3, 12px);
		border: 1px solid var(--color-border, #ccc);
		border-radius: var(--radius-sm, 6px);
		background: var(--color-surface, #fff);
		color: var(--color-text, #111);
	}
	.s-hint {
		font-size: var(--text-xs, 12px);
		color: var(--color-muted, #666);
	}
	.s-badge {
		font-size: var(--text-xs, 12px);
		font-weight: 600;
		padding: 2px var(--space-2, 8px);
		border-radius: var(--radius-pill, 999px);
		color: var(--color-text, #111);
		background: var(--color-surface-2, #eee);
	}
	.s-badge.accent {
		background: var(--color-accent-soft, #dbeafe);
	}
	.s-badge.success {
		color: var(--color-success, green);
	}
	.s-badge.warning {
		color: var(--color-warning, orange);
	}
	.s-badge.danger {
		color: var(--color-danger, red);
	}
	.s-card {
		display: flex;
		flex-direction: column;
		gap: var(--space-2, 8px);
		padding: var(--space-5, 20px);
		background: var(--color-surface, #fff);
		border: 1px solid var(--color-border, #ddd);
		border-radius: var(--radius-md, 10px);
		box-shadow: var(--shadow-md, none);
	}
	.s-card p {
		margin: 0;
		color: var(--color-muted, #666);
		font-size: var(--text-sm, 14px);
	}
	.s-alert {
		padding: var(--space-3, 12px) var(--space-4, 16px);
		border-radius: var(--radius-md, 10px);
		background: var(--color-accent-soft, #eef);
		color: var(--color-text, #111);
		font-size: var(--text-sm, 14px);
		border-left: 3px solid var(--color-accent, #2563eb);
	}
</style>
