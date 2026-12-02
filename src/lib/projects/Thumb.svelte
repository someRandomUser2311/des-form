<!--
	CSS-drawn project thumbnail. Colours come from the project's design system
	(content colours, not app chrome), shape from the project type.
-->
<script lang="ts">
	import type { ProjectKind, DesignSystem } from '#lib/ipc/projects.ts';

	interface Props {
		kind: ProjectKind;
		system?: DesignSystem;
	}

	let { kind, system }: Props = $props();

	const FALLBACK = { bg: '#f7f1e6', surface: '#fffaf1', text: '#2a2118', muted: '#6b5e4f', accent: '#b4532a', soft: '#e6d8bf' };
	const d = $derived(system?.swatches ?? FALLBACK);
	const bars = [40, 65, 50, 80, 58, 92, 70, 84, 60, 76];
</script>

<div class="thumb-art">
	{#if kind === 'landing'}
		<div class="mini" style:background={d.bg}>
			<div class="nav-l">
				{#each [0, 1, 2, 3] as i (i)}<i style:background={d.text}></i>{/each}
			</div>
			<div class="hero">
				<div class="bar" style="width:72%;height:8px" style:background={d.text}></div>
				<div class="bar" style="width:52%;height:8px" style:background={d.text}></div>
				<div class="bar" style="width:60%;height:3px;opacity:.35;margin-top:2px" style:background={d.text}></div>
				<div class="btnx" style:background={d.accent}></div>
			</div>
			<div class="img" style:background="linear-gradient(135deg, {d.soft}, {d.accent}55)"></div>
		</div>
	{:else if kind === 'dashboard'}
		<div class="mini" style:background={d.bg}>
			<div class="dash">
				<div class="side" style:background={d.soft}>
					<i style:background={d.accent} style="opacity:.9"></i>
					{#each [0, 1, 2] as i (i)}<i style:background={d.text}></i>{/each}
				</div>
				<div class="body">
					<div class="kpis">
						{#each [0, 1, 2] as i (i)}<div style:background={d.soft}></div>{/each}
					</div>
					<div class="chart" style:background={d.soft}>
						{#each bars as h, i (i)}<i style:height="{h}%" style:background={d.accent} style:opacity={0.45 + h / 200}></i>{/each}
					</div>
				</div>
			</div>
		</div>
	{:else if kind === 'deck'}
		<div class="slide" style:background={d.bg}>
			<div class="stack" style:background={d.soft}></div>
			<div class="bar" style="width:18%;height:3px" style:background={d.accent}></div>
			<div class="bar" style="width:70%;height:9px" style:background={d.text}></div>
			<div class="bar" style="width:46%;height:9px" style:background={d.text}></div>
			<div class="cols">
				<i style="height:45%" style:background={d.soft}></i>
				<i style="height:70%" style:background={d.soft}></i>
				<i style="height:100%" style:background={d.accent}></i>
			</div>
		</div>
	{:else}
		<div class="phones">
			{#each [false, kind === 'mobile', false] as on, i (i)}
				<div class="phone" style:background={d.bg}>
					<div class="bar" style="width:60%;height:3px;opacity:.5" style:background={d.text}></div>
					<div class="bar" style="width:90%;height:6px" style:background={d.text}></div>
					<div class="bar" style="width:70%;height:6px" style:background={d.text}></div>
					<div class="card-x" style:background={d.soft}></div>
					<div class="pill" style:background={on || (kind === 'prototype' && i === 1) ? d.accent : d.soft}></div>
				</div>
			{/each}
		</div>
	{/if}
</div>

<style>
	.thumb-art {
		position: absolute;
		inset: 0;
		isolation: isolate;
	}
	.mini {
		position: absolute;
		inset: 10px 14px 0;
		border-radius: 6px 6px 0 0;
		overflow: hidden;
		box-shadow: 0 2px 10px rgba(0, 0, 0, 0.12);
		display: flex;
		flex-direction: column;
	}
	.nav-l {
		height: 10px;
		display: flex;
		align-items: center;
		gap: 4px;
		padding: 0 8px;
	}
	.nav-l i {
		display: block;
		height: 3px;
		border-radius: 2px;
		width: 14px;
		opacity: 0.55;
	}
	.nav-l i:first-child {
		width: 22px;
		opacity: 0.9;
		margin-right: auto;
	}
	.bar {
		height: 5px;
		border-radius: 3px;
	}
	.hero {
		padding: 12px 12px 0;
		display: flex;
		flex-direction: column;
		gap: 5px;
	}
	.btnx {
		width: 34px;
		height: 9px;
		border-radius: 3px;
		margin-top: 4px;
	}
	.img {
		margin: 8px 12px 0;
		flex: 1;
		border-radius: 4px 4px 0 0;
	}
	.dash {
		display: grid;
		grid-template-columns: 26px 1fr;
		flex: 1;
	}
	.side {
		padding: 6px 5px;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.side i {
		height: 3px;
		border-radius: 2px;
		opacity: 0.5;
		display: block;
	}
	.body {
		padding: 7px;
		display: flex;
		flex-direction: column;
		gap: 5px;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 4px;
	}
	.kpis div {
		height: 18px;
		border-radius: 3px;
	}
	.chart {
		flex: 1;
		border-radius: 3px;
		display: flex;
		align-items: flex-end;
		gap: 3px;
		padding: 5px;
	}
	.chart i {
		flex: 1;
		border-radius: 2px 2px 0 0;
		display: block;
	}
	.slide {
		position: absolute;
		inset: 14px 18px;
		border-radius: 5px;
		box-shadow: 0 2px 10px rgba(0, 0, 0, 0.14);
		padding: 12px;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.stack {
		position: absolute;
		inset: 0;
		border-radius: 5px;
		transform: translate(6px, 6px);
		z-index: -1;
		opacity: 0.5;
	}
	.cols {
		display: flex;
		gap: 6px;
		margin-top: auto;
		align-items: flex-end;
		height: 36%;
	}
	.cols i {
		flex: 1;
		border-radius: 2px;
		display: block;
	}
	.phones {
		position: absolute;
		inset: 10px 0 0;
		display: flex;
		justify-content: center;
		gap: 10px;
	}
	.phone {
		width: 52px;
		border-radius: 8px 8px 0 0;
		padding: 8px 6px;
		display: flex;
		flex-direction: column;
		gap: 4px;
		box-shadow: 0 2px 10px rgba(0, 0, 0, 0.14);
	}
	.card-x {
		height: 26px;
		border-radius: 4px;
		margin-top: 4px;
	}
	.pill {
		height: 10px;
		border-radius: 3px;
		margin-top: auto;
		margin-bottom: 8px;
	}
</style>
