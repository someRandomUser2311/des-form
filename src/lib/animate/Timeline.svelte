<script lang="ts">
	import { ChevronRight, Info, Lock, Pause, Play, Plus, Repeat, SkipBack, TriangleAlert, ZoomIn, ZoomOut } from '@lucide/svelte';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import type { Animate } from './animate.svelte.ts';
	import {
		TRIGGERS,
		childDelay,
		dragBar,
		dragKey,
		dragStart,
		easeLabel,
		glyphPoints,
		sceneFor,
		trackEnd,
		triggerInfo,
		type DragStart,
		type Track,
		type TriggerKind
	} from './spec.ts';

	interface Props {
		anim: Animate;
		/** Selector of the element selected in the preview (for new scenes and animations). */
		selector: string | null;
		onAdd: () => void;
		onInfo: (message: string) => void;
		/** Comments pinned to moments of this project's tracks (AN-15). */
		pins?: { id: string; n: number; trackId: string; at: number; status: string }[];
		/** Double-click on a lane: pin a comment there. */
		onPinAt?: (trackId: string, at: number, x: number, y: number) => void;
		onOpenPin?: (id: string, x: number, y: number) => void;
	}
	let { anim, selector, onAdd, onInfo, pins = [], onPinAt, onOpenPin }: Props = $props();

	function laneDbl(e: MouseEvent, t: Track) {
		if (!onPinAt) return;
		const lane = (e.currentTarget as HTMLElement).getBoundingClientRect();
		const at = Math.round(Math.min(anim.length, Math.max(0, (e.clientX - lane.left) / anim.pps)) * 100) / 100;
		anim.pause();
		anim.selectTrack(t.id);
		anim.seek(at);
		onPinAt(t.id, at, e.clientX, e.clientY);
	}

	const LABEL = 200;
	let height = $state(280);
	let body: HTMLDivElement | undefined = $state();
	let ticksEl: HTMLDivElement | undefined = $state();
	let newScene = $state<DOMRect | null>(null);

	const scene = $derived(anim.scene);
	const tracks = $derived(scene?.tracks ?? []);
	const width = $derived(anim.length * anim.pps + 80);
	const ticks = $derived(Array.from({ length: Math.round(anim.length * 10) + 1 }, (_, i) => ({ t: i / 10, major: i % 5 === 0 })));
	const info = $derived(triggerInfo(scene?.trigger.type ?? 'load'));
	/** Performance warnings about this scene's tracks (AN-13), or about page-load motion. */
	const warnings = $derived(
		(anim.state?.perf.warnings ?? []).filter(
			(w) => tracks.some((t) => w.startsWith(`${t.id} `)) || (scene?.trigger.type === 'load' && w.includes('start on page load'))
		)
	);

	// Fit the scene to the panel when it changes.
	let fitted: string | null = null;
	$effect(() => {
		const id = scene?.id ?? null;
		if (!body || id === fitted) return;
		fitted = id;
		const w = body.clientWidth - LABEL - 60;
		if (w > 0) anim.pps = Math.round(Math.min(800, Math.max(200, w / anim.length)));
	});

	const n = (t: Track) => anim.counts[t.id] ?? (t.stagger ? 0 : 1);
	const perf = (t: Track) => anim.perfOf(t.id)?.class ?? 'compositor';
	const locked = (t: Track) => anim.custom.has(t.id) || anim.readOnly;

	// ---------------------------------------------------------------- drags
	type Drag =
		| { type: 'scrub' }
		| { type: 'grip'; y: number; h: number }
		| { type: 'bar' | 'key'; id: string; key: number; x: number; from: DragStart; moved: boolean };
	let drag: Drag | null = null;

	function scrubTo(clientX: number) {
		if (!ticksEl) return;
		const r = ticksEl.getBoundingClientRect();
		anim.seek((clientX - r.left) / anim.pps);
	}

	function startScrub(e: PointerEvent) {
		anim.pause();
		drag = { type: 'scrub' };
		scrubTo(e.clientX);
		e.preventDefault();
	}

	function startTrackDrag(e: PointerEvent, t: Track, type: 'bar' | 'key', key = 0) {
		e.stopPropagation();
		anim.selectTrack(t.id);
		if (locked(t)) {
			onInfo(anim.readOnly ? 'motion.json has errors: fix it in the code view first' : `${t.selector} is custom code: it's read-only on the timeline`);
			return;
		}
		drag = { type, id: t.id, key, x: e.clientX, from: dragStart(t, key), moved: false };
		e.preventDefault();
	}

	function onMove(e: PointerEvent) {
		if (!drag) return;
		if (drag.type === 'scrub') return scrubTo(e.clientX);
		if (drag.type === 'grip') {
			height = Math.min(innerHeight - 220, Math.max(160, drag.h - (e.clientY - drag.y)));
			return;
		}
		const d = drag;
		const dt = (e.clientX - d.x) / anim.pps;
		if (!d.moved && Math.abs(e.clientX - d.x) < 2) return;
		d.moved = true;
		anim.mutate((spec) => {
			const t = spec.scenes.flatMap((s) => s.tracks).find((x) => x.id === d.id);
			if (!t) return;
			if (d.type === 'bar') dragBar(t, d.from, dt);
			else dragKey(t, d.key, d.from, dt);
		});
	}

	function onUp() {
		const d = drag;
		drag = null;
		if (!d || (d.type !== 'bar' && d.type !== 'key') || !d.moved) return;
		const t = anim.track;
		if (!t) return;
		const what = d.type === 'bar' ? 'Moved' : 'Retimed';
		void anim.commit(`${what} ${t.selector} on the timeline`);
		onInfo(`${t.selector}: delay ${(t.delay ?? 0).toFixed(2)}s · ${t.duration.toFixed(2)}s → motion.json`);
	}

	function onKey(e: KeyboardEvent) {
		const el = e.target as HTMLElement | null;
		if (el?.closest('input, textarea, select, [contenteditable], .cm-editor')) return;
		if (e.metaKey || e.ctrlKey || e.altKey) return;
		if (e.code === 'Space') {
			e.preventDefault();
			anim.toggle();
		} else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
			e.preventDefault();
			const step = e.shiftKey ? 0.1 : 0.01;
			anim.pause();
			anim.seek(anim.time + (e.key === 'ArrowRight' ? step : -step));
		}
	}

	function pickScene(sel: HTMLSelectElement) {
		if (sel.value !== '__new') return anim.showScene(sel.value);
		// Put the select back; the menu offers the triggers.
		sel.value = scene?.id ?? '';
		newScene = sel.getBoundingClientRect();
	}

	function addScene(kind: TriggerKind) {
		newScene = null;
		const target = selector ?? (kind === 'load' || kind === 'scroll' || kind === 'loop' ? 'body' : null);
		if (!target) {
			onInfo('Select an element in the preview first, then add a scene for it');
			return;
		}
		let id = '';
		anim.mutate((spec) => {
			id = sceneFor(spec, kind, target).id;
		});
		anim.showScene(id);
		onInfo(`${triggerInfo(kind).label} scene for ${target}: add an animation or pick a preset`);
	}
</script>

<svelte:window onpointermove={onMove} onpointerup={onUp} onkeydown={onKey} />

<section class="tl" style:height="{height}px" aria-label="Timeline" data-tour="animate.timeline">
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div class="tl-grip" data-tip="Drag to resize the timeline" onpointerdown={(e) => ((drag = { type: 'grip', y: e.clientY, h: height }), e.preventDefault())}></div>
	<div class="tl-head">
		<select id="scene-select" class="select" aria-label="Scene" data-tip="Scenes: one per trigger" value={scene?.id ?? ''} onchange={(e) => pickScene(e.currentTarget)}>
			{#if !scene}<option value="">No scenes yet</option>{/if}
			{#each anim.spec.scenes as s (s.id)}
				<option value={s.id}>{triggerInfo(s.trigger.type).icon}  {anim.titleOf(s)} · {s.tracks.length}</option>
			{/each}
			<option value="__new">＋ New scene…</option>
		</select>
		<div class="vdivider"></div>
		<button class="btn ghost icon sm" data-tip="Restart" aria-label="Restart" onclick={() => anim.restart()}><SkipBack /></button>
		<button class="btn icon sm" class:primary={anim.playing} data-tip="Play / pause  Space" aria-label={anim.playing ? 'Pause' : 'Play'} onclick={() => anim.toggle()}>
			{#if anim.playing}<Pause />{:else}<Play />{/if}
		</button>
		<button class="btn ghost icon sm" class:active={anim.loop} aria-pressed={anim.loop} data-tip="Loop" aria-label="Loop" onclick={() => (anim.loop = !anim.loop)}><Repeat /></button>
		<div class="seg sm" role="radiogroup" aria-label="Speed">
			{#each [0.25, 0.5, 1] as s (s)}
				<button class:on={anim.speed === s} role="radio" aria-checked={anim.speed === s} data-tip="Play at {s}× speed" onclick={() => anim.setSpeed(s)}>{s}×</button>
			{/each}
		</div>
		<span class="readout" data-testid="readout">{anim.time.toFixed(2)}s <span>/ {anim.length.toFixed(2)}s</span></span>
		<span class="spacer"></span>
		<span class="icon-sm subtle"><ZoomOut /></span>
		<input type="range" class="zoom-r" min="200" max="800" bind:value={anim.pps} aria-label="Zoom" data-tip="Zoom the timeline" />
		<span class="icon-sm subtle"><ZoomIn /></span>
		<button class="btn sm" disabled={anim.readOnly} data-tip="Animate the selected element (fade up); tweak it in the inspector" onclick={onAdd}><span class="icon-sm"><Plus /></span>Add animation</button>
	</div>

	{#if anim.readOnly}
		<div class="callout danger small tl-error" role="alert">
			<span class="icon-sm"><TriangleAlert /></span><span>motion.json has errors, so the timeline is read-only until it's fixed in the code view: {anim.state?.errors[0]}</span>
		</div>
	{/if}

	{#if warnings.length}
		<div class="callout warning small tl-error" data-testid="perf-warn">
			<span class="icon-sm"><TriangleAlert /></span>
			<span>{warnings[0]}{#if warnings.length > 1}<span class="subtle" data-tip={warnings.slice(1).join('\n')}> · +{warnings.length - 1} more</span>{/if}</span>
		</div>
	{/if}

	<div class="tl-body" bind:this={body}>
		<div class="tl-grid" style:width="{LABEL + width}px">
			<div class="tl-ruler">
				<div class="tl-label">{tracks.length} track{tracks.length === 1 ? '' : 's'}<span class="spacer"></span><span class="badge">{info.label}</span></div>
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div class="tl-ticks" bind:this={ticksEl} style:width="{width}px" data-testid="ruler" onpointerdown={startScrub}>
					{#each ticks as k (k.t)}
						<div class="tick" class:major={k.major} style:left="{k.t * anim.pps}px">{#if k.major}<span>{k.t.toFixed(1)}s</span>{/if}</div>
					{/each}
					<div class="ph-knob" style:left="{anim.time * anim.pps}px"></div>
				</div>
			</div>

			{#each tracks as t (t.id)}
				{@const count = n(t)}
				{@const end = trackEnd(t, count)}
				{@const pc = perf(t)}
				{@const lock = locked(t)}
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					class="tl-row"
					class:sel={anim.trackId === t.id}
					class:hov={anim.hoverTrack === t.id}
					data-track={t.id}
					onmouseenter={() => (anim.hoverTrack = t.id)}
					onmouseleave={() => (anim.hoverTrack = null)}
				>
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<div class="tl-label" onclick={() => anim.selectTrack(t.id)}>
						{#if t.stagger}
							<button
								class="tl-twist"
								class:open={anim.expanded.has(t.id)}
								aria-label="Show children"
								aria-expanded={anim.expanded.has(t.id)}
								data-tip="Show each staggered child"
								onclick={(e) => {
									e.stopPropagation();
									if (anim.expanded.has(t.id)) anim.expanded.delete(t.id);
									else anim.expanded.add(t.id);
								}}><ChevronRight /></button
							>
						{:else}
							<span class="twist-gap"></span>
						{/if}
						<span class="perf {pc}" data-tip={anim.perfOf(t.id)?.note ?? ''}></span>
						<span class="tl-sel">{t.selector}</span>
						{#if t.stagger}<span class="tl-line">×{count}</span>{/if}
						<span class="spacer"></span>
						{#if anim.custom.has(t.id)}<span class="icon-sm subtle" data-tip="Custom code: edited by hand in the generated file, so it's read-only here"><Lock /></span>{/if}
						<svg class="glyph" width="22" height="14" viewBox="0 0 22 14" aria-label={easeLabel(t.easing)}><polyline fill="none" stroke="currentColor" stroke-width="1.5" points={glyphPoints(t.easing)} /></svg>
					</div>
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div class="tl-lane" style:width="{width}px" style:background-size="{anim.pps * 0.5}px 100%" ondblclick={(e) => laneDbl(e, t)}>
						{#each pins.filter((p) => p.trackId === t.id) as p (p.id)}
							<button
								class="cmark"
								class:sent={p.status === 'sent'}
								data-cm={p.n}
								style:left="{p.at * anim.pps}px"
								aria-label="Comment {p.n} at {p.at.toFixed(2)}s"
								data-tip="Comment #{p.n} · {p.at.toFixed(2)}s"
								onpointerdown={(e) => e.stopPropagation()}
								ondblclick={(e) => e.stopPropagation()}
								onclick={(e) => {
									e.stopPropagation();
									anim.pause();
									anim.selectTrack(t.id);
									anim.seek(p.at);
									onOpenPin?.(p.id, e.clientX, e.clientY);
								}}>{p.n}</button
							>
						{/each}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div
							class="tl-bar {pc}"
							class:custom={lock}
							data-bar={t.id}
							style:left="{(t.delay ?? 0) * anim.pps}px"
							style:width="{Math.max(6, (end - (t.delay ?? 0)) * anim.pps)}px"
							data-tip="{t.id} · {easeLabel(t.easing)} · drag to move"
							onpointerdown={(e) => startTrackDrag(e, t, 'bar')}
						>
							<span class="bar-name">{t.id}{t.stagger ? ` · ×${count}` : ''}</span>
						</div>
						{#each t.keyframes as k, i (i)}
							{@const at = (t.delay ?? 0) + k.offset * t.duration}
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								class="kd {pc}"
								class:custom={lock}
								data-kd="{t.id}:{i}"
								style:left="{at * anim.pps}px"
								data-tip="{Math.round(k.offset * 100)}% · {at.toFixed(2)}s · drag to retime"
								onpointerdown={(e) => startTrackDrag(e, t, 'key', i)}
							></div>
						{/each}
					</div>
				</div>
				{#if t.stagger && anim.expanded.has(t.id)}
					{#each Array.from({ length: count }, (_, i) => i) as i (i)}
						{@const d = childDelay(t, i, count)}
						<div class="tl-row child" data-child={t.id}>
							<div class="tl-label">
								<span class="tl-sel">{t.stagger.children} {i + 1}</span><span class="spacer"></span><span class="xs subtle mono">+{(d - (t.delay ?? 0)).toFixed(2)}s</span>
							</div>
							<div class="tl-lane" style:width="{width}px" style:background-size="{anim.pps * 0.5}px 100%">
								<div class="tl-bar {pc}" style:left="{d * anim.pps}px" style:width="{t.duration * anim.pps}px"></div>
								{#each t.keyframes as k, j (j)}
									<div class="kd ro {pc}" style:left="{(d + k.offset * t.duration) * anim.pps}px"></div>
								{/each}
							</div>
						</div>
					{/each}
				{/if}
			{:else}
				<div class="tl-foot">
					<span class="icon-sm"><Info /></span>
					{scene ? 'No animations in this scene yet.' : 'No animations yet.'} Select an element in the preview and press “Add animation”, pick a preset, or ask the agent.
				</div>
			{/each}
			{#if tracks.length}
				<div class="tl-foot"><span class="icon-sm"><Info /></span>{info.note}<span class="subtle">· Drag bars to move, diamonds to retime{onPinAt ? ' · double-click a lane to pin a comment at that time' : ''}</span></div>
			{/if}
			<div class="playhead" style:left="{LABEL + anim.time * anim.pps}px"></div>
		</div>
	</div>
</section>

<PopMenu anchor={newScene} width={220} onclose={() => (newScene = null)}>
	<div class="menu-label">New scene{selector ? ` for ${selector}` : ''}</div>
	{#each TRIGGERS as k (k.kind)}
		<button role="menuitem" onclick={() => addScene(k.kind)}><span class="mono">{k.icon}</span>{k.label}</button>
	{/each}
</PopMenu>

<style>
	.cmark {
		position: absolute;
		top: 5px;
		width: 22px;
		height: 22px;
		margin-left: -4px;
		border: 0;
		padding: 0;
		border-radius: 50% 50% 50% 3px;
		background: var(--comment);
		color: #fff;
		display: grid;
		place-items: center;
		font: 700 10.5px var(--font);
		z-index: 3;
		cursor: pointer;
		box-shadow:
			0 0 0 2px var(--surface),
			0 2px 6px rgba(0, 0, 0, 0.2);
	}
	.cmark.sent {
		opacity: 0.6;
	}
	.tl {
		flex: none;
		display: flex;
		flex-direction: column;
		background: var(--surface);
		border-top: 1px solid var(--border);
		position: relative;
		min-height: 160px;
	}
	.tl-grip {
		position: absolute;
		top: -5px;
		left: 0;
		right: 0;
		height: 10px;
		cursor: row-resize;
		z-index: 8;
	}
	.tl-grip::after {
		content: '';
		position: absolute;
		left: 50%;
		top: 3px;
		width: 38px;
		height: 4px;
		margin-left: -19px;
		border-radius: 3px;
		background: var(--border-strong);
	}
	.tl-head {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 7px 10px;
		border-bottom: 1px solid var(--border);
		overflow: hidden;
	}
	.tl-head .select {
		height: 28px;
		width: auto;
		min-width: 190px;
		max-width: 280px;
		font-weight: 560;
		font-size: 12.5px;
	}
	.tl-head .vdivider {
		margin: 4px 2px;
	}
	.tl-error {
		margin: 8px 10px 0;
		padding: 6px 10px;
	}
	.readout {
		font: 600 12px var(--font-mono);
		color: var(--text);
		padding: 0 6px;
		white-space: nowrap;
	}
	.readout span {
		color: var(--text-3);
		font-weight: 500;
	}
	.zoom-r {
		width: 80px;
		accent-color: var(--accent);
	}
	.tl-body {
		flex: 1;
		overflow: auto;
		position: relative;
	}
	.tl-grid {
		position: relative;
		min-height: 100%;
	}
	.tl-ruler {
		display: flex;
		height: 26px;
		position: sticky;
		top: 0;
		z-index: 6;
		background: var(--surface);
		border-bottom: 1px solid var(--border);
	}
	.tl-label {
		width: 200px;
		flex: none;
		position: sticky;
		left: 0;
		z-index: 4;
		background: var(--surface);
		border-right: 1px solid var(--border);
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 0 8px 0 10px;
		min-width: 0;
		cursor: pointer;
	}
	.tl-ruler .tl-label {
		z-index: 7;
		cursor: default;
		font-size: 11.5px;
		color: var(--text-2);
		font-weight: 600;
	}
	.tl-ticks {
		position: relative;
		cursor: ew-resize;
	}
	.tick {
		position: absolute;
		bottom: 0;
		width: 1px;
		height: 5px;
		background: var(--border-strong);
	}
	.tick.major {
		height: 11px;
		background: var(--text-3);
	}
	.tick span {
		position: absolute;
		bottom: 11px;
		left: 3px;
		font: 10px var(--font-mono);
		color: var(--text-3);
		white-space: nowrap;
	}
	.ph-knob {
		position: absolute;
		top: 3px;
		width: 12px;
		height: 16px;
		margin-left: -6px;
		background: var(--danger);
		border-radius: 3px 3px 7px 7px;
		z-index: 2;
	}
	.playhead {
		position: absolute;
		top: 26px;
		bottom: 0;
		width: 0;
		border-left: 1.5px solid var(--danger);
		z-index: 3;
		pointer-events: none;
	}
	.tl-row {
		display: flex;
		height: 34px;
		border-bottom: 1px solid var(--border);
	}
	.tl-row.child {
		height: 26px;
	}
	.tl-row.child .tl-label {
		padding-left: 34px;
		color: var(--text-2);
		cursor: default;
	}
	.tl-row:hover .tl-label,
	.tl-row.hov .tl-label {
		background: var(--surface-2);
	}
	.tl-row.sel .tl-label {
		background: var(--accent-soft);
	}
	.tl-row.sel .tl-lane {
		background-color: color-mix(in srgb, var(--accent) 5%, transparent);
	}
	.tl-lane {
		position: relative;
		background-image: linear-gradient(to right, var(--border) 1px, transparent 1px);
	}
	.tl-sel {
		font: 11.5px var(--font-mono);
		color: var(--text);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}
	.tl-line {
		font: 10.5px var(--font-mono);
		color: var(--text-3);
		flex: none;
	}
	.tl-twist,
	.twist-gap {
		width: 18px;
		height: 18px;
		flex: none;
	}
	.tl-twist {
		border: 0;
		background: none;
		color: var(--text-3);
		display: grid;
		place-items: center;
		cursor: pointer;
		border-radius: 4px;
		padding: 0;
	}
	.tl-twist :global(svg) {
		width: 14px;
		height: 14px;
		transition: transform 0.12s;
	}
	.tl-twist:hover {
		background: var(--surface-3);
		color: var(--text);
	}
	.tl-twist.open :global(svg) {
		transform: rotate(90deg);
	}
	.perf {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		flex: none;
		background: var(--success);
	}
	.perf.paint {
		background: var(--warning);
	}
	.perf.layout {
		background: var(--danger);
	}
	.glyph {
		flex: none;
		color: var(--text-3);
	}
	.tl-bar {
		position: absolute;
		top: 9px;
		height: 16px;
		border-radius: 5px;
		cursor: grab;
		overflow: hidden;
		background: color-mix(in srgb, var(--accent) 18%, transparent);
		border: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
	}
	.tl-bar.paint {
		background: color-mix(in srgb, var(--warning) 18%, transparent);
		border-color: color-mix(in srgb, var(--warning) 55%, transparent);
	}
	.tl-bar.layout {
		background: color-mix(in srgb, var(--danger) 14%, transparent);
		border-color: color-mix(in srgb, var(--danger) 50%, transparent);
	}
	.tl-bar.custom {
		cursor: not-allowed;
		border-style: dashed;
	}
	.tl-bar:active {
		cursor: grabbing;
	}
	.bar-name {
		position: absolute;
		left: 8px;
		top: 0;
		line-height: 14px;
		font-size: 10.5px;
		font-weight: 600;
		color: var(--text-2);
		white-space: nowrap;
	}
	.tl-row.child .tl-bar {
		top: 6px;
		height: 13px;
		cursor: default;
		opacity: 0.75;
	}
	.kd {
		position: absolute;
		top: 11px;
		width: 11px;
		height: 11px;
		margin-left: -5.5px;
		background: var(--surface);
		border: 2px solid var(--accent);
		transform: rotate(45deg);
		border-radius: 2px;
		cursor: ew-resize;
		z-index: 2;
	}
	.kd:hover {
		background: var(--accent);
	}
	.kd.paint {
		border-color: var(--warning);
	}
	.kd.paint:hover {
		background: var(--warning);
	}
	.kd.custom {
		cursor: not-allowed;
	}
	.tl-row.child .kd {
		top: 8px;
		width: 8px;
		height: 8px;
		margin-left: -4px;
		border-width: 1.5px;
		cursor: default;
	}
	.tl-foot {
		position: sticky;
		left: 0;
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 12px;
		font-size: 12px;
		color: var(--text-3);
		width: max-content;
		max-width: 100%;
	}
</style>
