<script lang="ts">
	import type { Bezier } from './spec.ts';
	import { num } from './spec.ts';

	interface Props {
		value: Bezier;
		/** While dragging a handle. */
		oninput: (v: Bezier) => void;
		/** When a handle is let go. */
		onchange: (v: Bezier) => void;
	}
	let { value, oninput, onchange }: Props = $props();

	const X = (x: number) => 20 + x * 180;
	const Y = (y: number) => 150 - y * 100;
	let svg: SVGSVGElement | undefined = $state();
	let dragging: 0 | 2 | null = null;
	let current: Bezier = [0, 0, 1, 1];

	function start(e: PointerEvent, i: 0 | 2) {
		e.preventDefault();
		(e.currentTarget as Element).setPointerCapture(e.pointerId);
		dragging = i;
		current = [...value];
	}
	function move(e: PointerEvent) {
		if (dragging === null || !svg) return;
		const m = svg.getScreenCTM();
		if (!m) return;
		const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
		const x = Math.min(1, Math.max(0, (p.x - 20) / 180));
		const y = Math.min(1.4, Math.max(-0.4, (150 - p.y) / 100));
		current[dragging] = Math.round(x * 100) / 100;
		current[dragging + 1] = Math.round(y * 100) / 100;
		oninput([...current]);
	}
	function end() {
		if (dragging === null) return;
		dragging = null;
		onchange([...current]);
	}
	const text = $derived(`cubic-bezier(${value.map(num).join(', ')})`);
</script>

<svg class="bez" bind:this={svg} viewBox="0 0 220 200" role="img" aria-label="Easing curve {text}" onpointermove={move} onpointerup={end} onpointercancel={end}>
	<rect x="20" y="50" width="180" height="100" fill="none" stroke="var(--border-strong)" stroke-dasharray="3 3" />
	<line x1={X(0)} y1={Y(0)} x2={X(1)} y2={Y(1)} stroke="var(--border-strong)" />
	<line x1={X(0)} y1={Y(0)} x2={X(value[0])} y2={Y(value[1])} stroke="var(--text-3)" stroke-width="1.2" />
	<line x1={X(1)} y1={Y(1)} x2={X(value[2])} y2={Y(value[3])} stroke="var(--text-3)" stroke-width="1.2" />
	<path d="M{X(0)},{Y(0)} C{X(value[0])},{Y(value[1])} {X(value[2])},{Y(value[3])} {X(1)},{Y(1)}" fill="none" stroke="var(--accent)" stroke-width="2.5" />
	<circle cx={X(0)} cy={Y(0)} r="3.5" fill="var(--text-3)" />
	<circle cx={X(1)} cy={Y(1)} r="3.5" fill="var(--text-3)" />
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<circle class="h" data-handle="1" cx={X(value[0])} cy={Y(value[1])} r="7" fill="var(--surface)" stroke="var(--accent)" stroke-width="2.5" onpointerdown={(e) => start(e, 0)} />
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<circle class="h" data-handle="2" cx={X(value[2])} cy={Y(value[3])} r="7" fill="var(--surface)" stroke="var(--accent)" stroke-width="2.5" onpointerdown={(e) => start(e, 2)} />
	<text x="22" y="164" font-size="9" fill="var(--text-3)" font-family="var(--font-mono)">time →</text>
	<text x="160" y="44" font-size="9" fill="var(--text-3)" font-family="var(--font-mono)">progress</text>
</svg>
<div class="bez-val"><span class="grow mono" data-testid="bezier-text">{text}</span></div>

<style>
	.bez {
		width: 100%;
		display: block;
		background: var(--surface-2);
		border-radius: 10px;
		touch-action: none;
	}
	.h {
		cursor: grab;
	}
	.bez-val {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 11.5px;
		color: var(--text-2);
	}
</style>
