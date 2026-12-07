<script lang="ts">
	/**
	 * Tokens per day as stacked bars (input, cached input, output), hand-drawn
	 * SVG with a hover tooltip. The page offers the same numbers as a table.
	 */
	import { niceStep, short, type Day } from './report.ts';

	let { days }: { days: Day[] } = $props();

	let width = $state(640);
	let hover = $state<number | null>(null);
	let tipX = $state(0);
	let tipY = $state(0);

	const H = 230;
	const L = 44;
	const R = 6;
	const T = 10;
	const B = 24;
	const ih = H - T - B;

	const W = $derived(Math.max(width, 320));
	const iw = $derived(W - L - R);
	const max = $derived(Math.max(1, ...days.map((d) => d.input + d.cached + d.output)));
	const step = $derived(niceStep(max));
	const top = $derived(Math.ceil(max / step) * step);
	const y = (v: number) => T + ih - (v / top) * ih;
	const bw = $derived(iw / Math.max(days.length, 1));
	const barW = $derived(Math.max(2, Math.min(28, bw * 0.62)));
	const ticks = $derived.by(() => {
		const out: number[] = [];
		for (let v = 0; v <= top + 1e-9; v += step) out.push(v);
		return out;
	});
	const every = $derived(Math.ceil(days.length / 8));

	const SERIES = [
		['input', 'var(--s1)'],
		['cached', 'var(--s2)'],
		['output', 'var(--s3)']
	] as const;

	/** Stacked segments, the top one with rounded corners. */
	function segments(d: Day, i: number) {
		const cx = L + bw * i + bw / 2;
		const x0 = cx - barW / 2;
		const parts = SERIES.filter(([k]) => d[k] > 0);
		let acc = 0;
		return parts.map(([k, fill], j) => {
			const h = (d[k] / top) * ih;
			const hh = Math.max(h - (j > 0 ? 2 : 0), 0.5);
			const yy = y(acc + d[k]);
			acc += d[k];
			const r = j === parts.length - 1 ? Math.min(4, barW / 2, hh) : 0;
			const path = `M${x0},${yy + hh} V${yy + r} Q${x0},${yy} ${x0 + r},${yy} H${x0 + barW - r} Q${x0 + barW},${yy} ${x0 + barW},${yy + r} V${yy + hh} Z`;
			return { k, fill, path };
		});
	}

	const label = (at: number, opts: Intl.DateTimeFormatOptions = { month: 'short', day: 'numeric' }) => new Date(at).toLocaleDateString('en-US', opts);

	function move(e: MouseEvent, i: number) {
		const box = (e.currentTarget as SVGElement).ownerSVGElement!.parentElement!.getBoundingClientRect();
		hover = i;
		const x = e.clientX - box.left + 14;
		tipX = Math.min(x, box.width - 200);
		tipY = Math.max(0, e.clientY - box.top - 40);
	}
</script>

<div class="chart-wrap" bind:clientWidth={width}>
	<svg class="chart" class:hovering={hover != null} width="100%" height={H} viewBox="0 0 {W} {H}" role="img" aria-label="Stacked bar chart of tokens per day" data-testid="usage-chart">
		{#each ticks as v (v)}
			<line class="grid" x1={L} x2={W - R} y1={y(v)} y2={y(v)} />
			<text x={L - 8} y={y(v) + 4} text-anchor="end">{short(v)}</text>
		{/each}
		{#each days as d, i (d.at)}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<rect class="hit" x={L + bw * i} y={T} width={bw} height={ih} onmousemove={(e) => move(e, i)} onmouseleave={() => (hover = null)} />
			<g class="col" class:hov={hover === i}>
				{#each segments(d, i) as s (s.k)}<path fill={s.fill} d={s.path} />{/each}
			</g>
			{#if i % every === 0 || (i === days.length - 1 && i % every >= every * 0.6)}
				<text x={L + bw * i + bw / 2} y={H - 6} text-anchor="middle">{label(d.at)}</text>
			{/if}
		{/each}
	</svg>
	{#if hover != null && days[hover]}
		{@const d = days[hover]}
		<div class="tip" style:left="{tipX}px" style:top="{tipY}px" role="tooltip">
			<b>{label(d.at, { weekday: 'short', month: 'short', day: 'numeric' })}</b><span class="subtle"> · {d.requests} request{d.requests === 1 ? '' : 's'}</span>
			<div class="trow"><span><i style:background="var(--s1)"></i>Input</span><span class="num">{d.input.toLocaleString()}</span></div>
			<div class="trow"><span><i style:background="var(--s2)"></i>Cached input</span><span class="num">{d.cached.toLocaleString()}</span></div>
			<div class="trow"><span><i style:background="var(--s3)"></i>Output</span><span class="num">{d.output.toLocaleString()}</span></div>
		</div>
	{/if}
</div>

<style>
	.chart-wrap {
		position: relative;
		padding: 8px 16px 14px;
	}
	.chart :global(text) {
		fill: var(--text-3);
		font-size: 11px;
		font-family: var(--font);
	}
	.grid {
		stroke: var(--border);
		stroke-width: 1;
	}
	.hit {
		fill: transparent;
		cursor: crosshair;
	}
	.col path {
		transition: opacity 0.1s;
	}
	.hovering .col:not(.hov) path {
		opacity: 0.45;
	}
	.tip {
		position: absolute;
		pointer-events: none;
		min-width: 180px;
		padding: 9px 11px;
		border-radius: 10px;
		background: var(--surface);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
		font-size: 12px;
		z-index: 5;
	}
	.trow {
		display: flex;
		justify-content: space-between;
		gap: 14px;
		margin-top: 4px;
	}
	.trow span:first-child {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	.tip i {
		width: 8px;
		height: 8px;
		border-radius: 2px;
		display: inline-block;
	}
	.num {
		font-variant-numeric: tabular-nums;
		font-weight: 560;
	}
</style>
