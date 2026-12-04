<script lang="ts">
	import { easingCss, num, springSamples, type Spring } from './spec.ts';

	interface Props {
		value: Spring;
		/** While a slider moves. */
		oninput: (v: Spring) => void;
		/** When a slider is let go. */
		onchange: (v: Spring) => void;
	}
	let { value, oninput, onchange }: Props = $props();

	const s = $derived(springSamples(value));
	const points = $derived(s.pts.map((y, i) => `${(10 + (i / (s.pts.length - 1)) * 200).toFixed(1)},${(76 - y * 50).toFixed(1)}`).join(' '));
	const SLIDERS: { key: keyof Spring; label: string; min: number; max: number; step: number }[] = [
		{ key: 'stiffness', label: 'Stiffness', min: 60, max: 700, step: 1 },
		{ key: 'damping', label: 'Damping', min: 4, max: 50, step: 1 },
		{ key: 'mass', label: 'Mass', min: 0.5, max: 3, step: 0.1 }
	];
	const set = (key: keyof Spring, v: string) => ({ ...value, [key]: Number(v) });
</script>

<svg class="bez" viewBox="0 0 220 96" role="img" aria-label="Spring response">
	<line x1="10" x2="210" y1="76" y2="76" stroke="var(--border-strong)" stroke-dasharray="3 3" />
	<line x1="10" x2="210" y1="26" y2="26" stroke="var(--border-strong)" stroke-dasharray="3 3" />
	<polyline fill="none" stroke="var(--accent)" stroke-width="2.2" {points} />
	<text x="12" y="90" font-size="9" fill="var(--text-3)" font-family="var(--font-mono)">0</text>
	<text x="186" y="90" font-size="9" fill="var(--text-3)" font-family="var(--font-mono)">{s.settle.toFixed(2)}s</text>
</svg>
{#each SLIDERS as sl (sl.key)}
	<label class="slider-row">
		<span>{sl.label}</span>
		<input
			type="range"
			min={sl.min}
			max={sl.max}
			step={sl.step}
			value={value[sl.key]}
			aria-label={sl.label}
			oninput={(e) => oninput(set(sl.key, e.currentTarget.value))}
			onchange={(e) => onchange(set(sl.key, e.currentTarget.value))}
		/>
		<span class="v">{num(value[sl.key])}</span>
	</label>
{/each}
<div class="xs subtle">Settles in {s.settle.toFixed(2)}s, so the duration follows the spring. Written to CSS as:</div>
<div class="snippet">{easingCss({ spring: value })}</div>

<style>
	.bez {
		width: 100%;
		display: block;
		background: var(--surface-2);
		border-radius: 10px;
	}
	.slider-row {
		display: grid;
		grid-template-columns: 70px 1fr 38px;
		align-items: center;
		gap: 8px;
		font-size: 12px;
	}
	.slider-row input {
		accent-color: var(--accent);
		width: 100%;
	}
	.slider-row .v {
		font: 11.5px var(--font-mono);
		text-align: right;
		color: var(--text-2);
	}
	.snippet {
		font: 10.5px/1.5 var(--font-mono);
		background: var(--code-bg);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 8px 10px;
		word-break: break-all;
		color: var(--text-2);
		max-height: 74px;
		overflow: auto;
	}
</style>
