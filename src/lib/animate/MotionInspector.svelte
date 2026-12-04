<script lang="ts">
	import { Gauge, Lock, MousePointerClick, Plus, RefreshCw, Sparkles, Trash2, WandSparkles, X, Zap } from '@lucide/svelte';
	import type { Animate } from './animate.svelte.ts';
	import BezierEditor from './BezierEditor.svelte';
	import SpringEditor from './SpringEditor.svelte';
	import {
		BEZIERS,
		DEFAULT_SPRING,
		EASE_CHIPS,
		KEY_PROPS,
		PRESETS,
		TRIGGERS,
		addKeyframe,
		bezierOf,
		easeLabel,
		isSpring,
		locate,
		moveTrack,
		removeTrack,
		springDuration,
		stateClasses,
		rootOf,
		heldLabel,
		type HeldState,
		triggerInfo,
		usedProps,
		type Bezier,
		type Keyframe,
		type KeyframeProp,
		type MotionSpec,
		type Order,
		type Preset,
		type Spring,
		type Track,
		type TriggerKind
	} from './spec.ts';

	interface Props {
		anim: Animate;
		/** The element selected in the preview. */
		selection: { selector: string; label: string; hasChildren: boolean } | null;
		/** Ask the agent about this track (attach it to the composer). */
		onAsk: (track: Track) => void;
		onInfo: (message: string, kind?: 'info' | 'error') => void;
		onClose: () => void;
	}
	let { anim, selection, onAsk, onInfo, onClose }: Props = $props();

	let tab = $state<'anim' | 'presets' | 'code'>('anim');
	let codeTab = $state<'css' | 'js' | 'json'>('css');

	const tr = $derived(anim.track);
	const scene = $derived(anim.scene);
	const locked = $derived(!!tr && (anim.custom.has(tr.id) || anim.readOnly));
	const perf = $derived(tr ? anim.perfOf(tr.id) : null);
	const count = $derived(tr ? (anim.counts[tr.id] ?? 0) : 0);
	const cols = $derived(tr ? usedProps(tr) : []);
	const unused = $derived(tr ? KEY_PROPS.filter((p) => !cols.includes(p)) : []);
	const spring = $derived(tr && isSpring(tr.easing) ? tr.easing.spring : null);
	/** Chips to hold an interaction state on the track's element (AN-9). */
	const heldChips = $derived.by<HeldState[]>(() => {
		if (!tr || !scene) return [];
		const root = rootOf(scene, tr);
		return [{ kind: 'hover' }, { kind: 'active' }, { kind: 'focus' }, ...stateClasses(anim.spec, root).map((c) => ({ kind: 'class' as const, ...c }))];
	});
	function hold(h: HeldState) {
		const note = anim.hold(h);
		if (note) onInfo(note);
	}

	/** Edit the selected track and save. */
	function change(label: string, fn: (t: Track, spec: MotionSpec) => void) {
		const id = tr?.id;
		if (!id || locked) return;
		anim.edit(label, (spec) => {
			const at = locate(spec, id);
			if (at) fn(at.track, spec);
		});
	}
	/** Edit without saving (while dragging a handle or slider). */
	function live(fn: (t: Track) => void) {
		const id = tr?.id;
		if (!id || locked) return;
		anim.mutate((spec) => {
			const at = locate(spec, id);
			if (at) fn(at.track);
		});
	}

	const seconds = (v: string, lo: number) => {
		const n = Number.parseFloat(v);
		return Number.isFinite(n) ? Math.min(20, Math.max(lo, Math.round(n * 100) / 100)) : null;
	};

	function setTiming(field: 'duration' | 'delay', v: string) {
		const n = seconds(v, field === 'duration' ? 0.02 : 0);
		if (n === null) return;
		change(`Set the ${field} of ${tr?.selector}`, (t) => {
			t[field] = n;
		});
	}

	function setTrigger(kind: TriggerKind) {
		const id = tr?.id;
		if (!id || locked || kind === scene?.trigger.type) return;
		let target = '';
		anim.edit(`Moved ${tr?.selector} to ${triggerInfo(kind).label}`, (spec) => {
			target = moveTrack(spec, id, kind)?.id ?? '';
		});
		if (target) anim.showScene(target);
		anim.trackId = id;
		onInfo(`Moved ${tr?.selector} to “${triggerInfo(kind).label}”`);
	}

	function setEasing(name: string) {
		change(`Set the easing of ${tr?.selector}`, (t) => {
			if (name === 'spring') {
				t.easing = { spring: { ...DEFAULT_SPRING } };
				t.duration = springDuration(DEFAULT_SPRING, t.keyframes);
			} else t.easing = name;
		});
	}

	function setKind(kind: 'curve' | 'spring') {
		if (!tr || (kind === 'spring') === !!spring) return;
		setEasing(kind === 'spring' ? 'spring' : 'emphasized');
	}

	const applyBezier = (t: Track, v: Bezier) => {
		t.easing = { cubicBezier: v };
	};
	const applySpring = (t: Track, v: Spring) => {
		t.easing = { spring: v };
		t.duration = springDuration(v, t.keyframes);
	};

	function setKey(i: number, key: KeyframeProp | 'offset', v: string, numeric: boolean) {
		change(`Edited a keyframe of ${tr?.selector}`, (t) => {
			const k = t.keyframes[i];
			if (!k) return;
			if (key === 'offset') {
				if (i === 0 || i === t.keyframes.length - 1) return;
				const n = Number.parseFloat(v) / 100;
				if (!Number.isFinite(n)) return;
				k.offset = Math.min(t.keyframes[i + 1].offset - 0.01, Math.max(t.keyframes[i - 1].offset + 0.01, Math.round(n * 1000) / 1000));
				return;
			}
			const rec = k as unknown as Record<string, number | string | undefined>;
			if (v.trim() === '') delete rec[key];
			else if (numeric) {
				const n = Number.parseFloat(v);
				if (Number.isFinite(n)) rec[key] = n;
			} else rec[key] = v.trim();
		});
	}

	function addProp(key: KeyframeProp) {
		const p = KEY_PROPS.find((x) => x.key === key);
		if (!p) return;
		const start: Partial<Record<KeyframeProp, number | string>> = { opacity: 1, x: 0, y: 0, scale: 1, rotate: 0, blur: 0, clip: 0, shadow: '0 0 0 rgba(0, 0, 0, 0)', color: 'currentColor', background: 'transparent', width: 'auto', height: 'auto' };
		change(`Animated ${key} on ${tr?.selector}`, (t) => {
			for (const k of t.keyframes) (k as unknown as Record<string, unknown>)[key] = start[key];
		});
	}

	function removeKey(i: number) {
		change(`Removed a keyframe of ${tr?.selector}`, (t) => {
			if (i > 0 && i < t.keyframes.length - 1) t.keyframes.splice(i, 1);
		});
	}

	function remove() {
		const t = tr;
		if (!t || locked) return;
		anim.edit(`Removed the animation of ${t.selector}`, (spec) => removeTrack(spec, t.id));
		anim.trackId = null;
		onInfo(`Removed the animation from ${t.selector}`);
	}

	function setStagger(field: 'step' | 'order' | 'children', v: string) {
		change(`Edited the stagger of ${tr?.selector}`, (t) => {
			if (!t.stagger) return;
			if (field === 'step') {
				const n = seconds(v, 0);
				if (n !== null) t.stagger.step = n;
			} else if (field === 'order') t.stagger.order = v as Order;
			else if (v.trim()) t.stagger.children = v.trim();
		});
	}

	async function preset(p: Preset) {
		const note = await anim.apply(p, selection);
		if (!note) onInfo('Select an element in the preview first', 'info');
		else {
			onInfo(note);
			tab = 'anim';
		}
	}

	/** Lines of the generated file, with the selected track's block marked. */
	const code = $derived.by(() => {
		const st = anim.state;
		if (!st) return [];
		const text = codeTab === 'css' ? st.css : codeTab === 'js' ? st.js : JSON.stringify(anim.spec, null, 2);
		const lines = text.split('\n');
		let inside = false;
		return lines.map((l) => {
			if (tr && codeTab !== 'json' && l.includes(`kiln:begin track:${tr.id} `)) inside = true;
			const hl = inside || (codeTab === 'json' && !!tr && l.includes(`"id": "${tr.id}"`));
			if (tr && l.includes(`kiln:end track:${tr.id} `)) inside = false;
			return { l, hl };
		});
	});
	let codeBox: HTMLDivElement | undefined = $state();
	$effect(() => {
		void code;
		if (tab !== 'code' || !codeBox) return;
		const first = codeBox.querySelector('.cl.hl');
		first?.scrollIntoView({ block: 'center' });
	});

	const fmt = (v: number | string | undefined) => (v === undefined ? '' : String(v));
	const ORDERS: [Order, string][] = [
		['first', 'First → last'],
		['last', 'Last → first'],
		['center', 'From center'],
		['random', 'Random']
	];
</script>

<aside class="inspector" aria-label="Motion inspector" data-tour="animate.inspector">
	<div class="tabs ihead" role="tablist">
		<button role="tab" aria-selected={tab === 'anim'} class:on={tab === 'anim'} onclick={() => (tab = 'anim')} data-tip="Timing, easing and keyframes of the selected track">Animation</button>
		<button role="tab" aria-selected={tab === 'presets'} class:on={tab === 'presets'} onclick={() => (tab = 'presets')} data-tip="Ready-made animations for the selected element">Presets</button>
		<button role="tab" aria-selected={tab === 'code'} class:on={tab === 'code'} onclick={() => (tab = 'code')} data-tip="The code generated from motion.json">Code</button>
		<span class="spacer"></span>
		<button class="btn ghost icon sm close" aria-label="Hide the inspector" data-tip="Hide the inspector  I" onclick={onClose}><X /></button>
	</div>

	{#if tab === 'anim'}
		<div class="scroll" role="tabpanel" aria-label="Animation">
			{#if !tr}
				{#if selection}
					<div class="isec">
						<div class="row"><b class="mono">{selection.label}</b></div>
						<div class="empty">
							<div class="empty-icon"><WandSparkles /></div>
							<b>No animation{scene ? ` in “${anim.titleOf(scene)}”` : ''}</b>
							<p class="small">Add one here, pick a preset, or ask the agent in chat.</p>
							<div class="row center">
								<button class="btn primary sm" disabled={anim.readOnly} onclick={() => preset(PRESETS[0])}><span class="icon-sm"><Plus /></span>Fade up</button>
								<button class="btn sm" onclick={() => (tab = 'presets')}>Presets</button>
							</div>
						</div>
					</div>
				{:else}
					<div class="empty">
						<div class="empty-icon"><MousePointerClick /></div>
						<b>Select a track or element</b>
						<p class="small">Click a track in the timeline or an element in the preview to edit its timing, easing and keyframes.</p>
						<div class="keys small">
							<span class="kbd">Space</span><span>Play / pause</span>
							<span><span class="kbd">←</span> <span class="kbd">→</span></span><span>Step 10ms (⇧ 100ms)</span>
						</div>
					</div>
				{/if}
			{:else}
				<div class="isec">
					<div class="row">
						<b class="mono sel-name" data-testid="track-selector">{tr.selector}</b>
						{#if tr.stagger}<span class="badge">{count} children</span>{/if}
						<span class="spacer"></span>
						<button class="btn ghost icon sm" data-tip="Ask the agent about this track" aria-label="Ask the agent" onclick={() => onAsk(tr)}><Sparkles /></button>
						<button class="btn ghost icon sm danger" data-tip="Remove the animation" aria-label="Remove animation" disabled={locked} onclick={remove}><Trash2 /></button>
					</div>
					<div class="row small">
						{#if scene}<span class="badge accent">{anim.titleOf(scene)}</span>{/if}
						<span class="muted mono">{tr.id}</span>
					</div>
					<div class="row state-row" role="group" aria-label="Preview state">
						<span class="xs subtle state-lbl" data-tip="Hold an interaction state on this element, without the pointer">Preview state</span>
						{#each heldChips as h (heldLabel(h))}
							{@const on = !!anim.held && heldLabel(anim.held.state) === heldLabel(h)}
							<button class="chip sm state-chip" class:on aria-pressed={on} data-tip={on ? 'Release this state' : `Hold ${heldLabel(h)} on ${rootOf(scene!, tr)}`} onclick={() => hold(h)}>{heldLabel(h)}</button>
						{/each}
					</div>
				</div>

				{#if anim.custom.has(tr.id)}
					<div class="isec">
						<div class="callout warning small"><span class="icon-sm"><Lock /></span><span><b>Custom code.</b> This track's generated code was edited by hand, so it's read-only here and the timeline may not match what ships.</span></div>
						<button class="btn sm" onclick={() => void anim.commit(`Regenerated ${tr.selector}`, [tr.id])}><span class="icon-sm"><RefreshCw /></span>Replace with generated code</button>
					</div>
				{/if}

				<fieldset class="fs" disabled={locked}>
					<div class="isec">
						<div class="isec-h">Timing</div>
						<div class="pgrid">
							<label class="prop full"><span class="k">Trigger</span>
								<select aria-label="Trigger" value={scene?.trigger.type} onchange={(e) => setTrigger(e.currentTarget.value as TriggerKind)}>
									{#each TRIGGERS as k (k.kind)}<option value={k.kind}>{k.label}</option>{/each}
								</select>
							</label>
							<label class="prop"><span class="k">Duration</span><input aria-label="Duration" value={tr.duration.toFixed(2)} onchange={(e) => setTiming('duration', e.currentTarget.value)} /><span class="k">s</span></label>
							<label class="prop"><span class="k">Delay</span><input aria-label="Delay" value={(tr.delay ?? 0).toFixed(2)} onchange={(e) => setTiming('delay', e.currentTarget.value)} /><span class="k">s</span></label>
							<label class="prop"><span class="k">Repeat</span>
								<select
									aria-label="Repeat"
									value={String(tr.iterations ?? 1)}
									onchange={(e) => {
										const v = e.currentTarget.value;
										change(`Set the repeat of ${tr.selector}`, (t) => {
											if (v === '1') delete t.iterations;
											else t.iterations = v === 'infinite' ? 'infinite' : Number(v);
										});
									}}
								>
									{#each ['1', '2', '3', 'infinite'] as v (v)}<option value={v}>{v === 'infinite' ? 'Infinite' : v}</option>{/each}
								</select>
							</label>
							<label class="prop"><span class="k">Direction</span>
								<select
									aria-label="Direction"
									value={tr.direction ?? 'normal'}
									onchange={(e) => {
										const v = e.currentTarget.value as Track['direction'];
										change(`Set the direction of ${tr.selector}`, (t) => {
											if (v === 'normal') delete t.direction;
											else t.direction = v;
										});
									}}
								>
									{#each ['normal', 'reverse', 'alternate', 'alternate-reverse'] as v (v)}<option value={v}>{v}</option>{/each}
								</select>
							</label>
							<label class="prop full"><span class="k">Fill</span>
								<select
									aria-label="Fill"
									value={tr.fill ?? 'both'}
									onchange={(e) => {
										const v = e.currentTarget.value as Track['fill'];
										change(`Set the fill of ${tr.selector}`, (t) => {
											if (v === 'both') delete t.fill;
											else t.fill = v;
										});
									}}
								>
									{#each ['both', 'forwards', 'backwards', 'none'] as v (v)}<option value={v}>{v}</option>{/each}
								</select>
							</label>
						</div>
					</div>

					<div class="isec">
						<div class="isec-h">
							Easing<span class="spacer"></span>
							<div class="seg sm" role="radiogroup" aria-label="Easing kind">
								<button role="radio" aria-checked={!spring} class:on={!spring} onclick={() => setKind('curve')}>Curve</button>
								<button role="radio" aria-checked={!!spring} class:on={!!spring} onclick={() => setKind('spring')}>Spring</button>
							</div>
						</div>
						<div class="row chips">
							{#each EASE_CHIPS as name (name)}
								<button class="chip sm" class:on={easeLabel(tr.easing) === name} data-tip="cubic-bezier({BEZIERS[name].join(', ')})" onclick={() => setEasing(name)}>{name}</button>
							{/each}
							<button class="chip sm" class:on={!!spring} data-tip="A physical spring; the duration follows how long it takes to settle" onclick={() => setEasing('spring')}>spring</button>
						</div>
						{#if spring}
							<SpringEditor value={spring} oninput={(v) => live((t) => applySpring(t, v))} onchange={(v) => change(`Tuned the spring of ${tr.selector}`, (t) => applySpring(t, v))} />
						{:else}
							<BezierEditor value={bezierOf(tr.easing) ?? BEZIERS.smooth} oninput={(v) => live((t) => applyBezier(t, v))} onchange={(v) => change(`Set the easing of ${tr.selector}`, (t) => applyBezier(t, v))} />
						{/if}
					</div>

					<div class="isec">
						<div class="isec-h">Stagger</div>
						{#if tr.stagger}
							<div class="pgrid">
								<label class="prop"><span class="k">Step</span><input aria-label="Stagger step" value={tr.stagger.step.toFixed(2)} onchange={(e) => setStagger('step', e.currentTarget.value)} /><span class="k">s</span></label>
								<label class="prop"><span class="k">Order</span>
									<select aria-label="Stagger order" value={tr.stagger.order ?? 'first'} onchange={(e) => setStagger('order', e.currentTarget.value)}>
										{#each ORDERS as [v, name] (v)}<option value={v}>{name}</option>{/each}
									</select>
								</label>
								<label class="prop full"><span class="k">Children</span><input class="mono" aria-label="Staggered children" value={tr.stagger.children} onchange={(e) => setStagger('children', e.currentTarget.value)} /></label>
							</div>
							<p class="xs subtle">Applies to {count} <span class="mono">{tr.stagger.children}</span> children of <span class="mono">{tr.selector}</span>.</p>
							<button class="btn ghost sm" onclick={() => change(`Removed the stagger of ${tr.selector}`, (t) => delete t.stagger)}>Animate as one element</button>
						{:else}
							<button class="btn sm" data-tip="Animate the element's children one after another" onclick={() => change(`Staggered the children of ${tr.selector}`, (t) => (t.stagger = { children: '*', step: 0.08 }))}><span class="icon-sm"><Plus /></span>Stagger the children</button>
						{/if}
					</div>

					<div class="isec">
						<div class="isec-h">
							Keyframes<span class="spacer"></span>
							<button class="btn ghost sm" data-tip="Add a keyframe between the last two" onclick={() => change(`Added a keyframe to ${tr.selector}`, (t) => addKeyframe(t))}><span class="icon-sm"><Plus /></span>Keyframe</button>
						</div>
						<div class="kft-wrap">
							<table class="kft" data-testid="keyframes">
								<thead>
									<tr>
										<th>At</th>
										{#each cols as p (p.key)}<th>{p.key}{#if p.unit}<span class="unit"> {p.unit}</span>{/if}</th>{/each}
										<th></th>
									</tr>
								</thead>
								<tbody>
									{#each tr.keyframes as k, i (i)}
										<tr>
											<td><input aria-label="Keyframe {i + 1} position" value="{Math.round(k.offset * 100)}%" readonly={i === 0 || i === tr.keyframes.length - 1} onchange={(e) => setKey(i, 'offset', e.currentTarget.value, true)} /></td>
											{#each cols as p (p.key)}
												<td><input aria-label="Keyframe {i + 1} {p.key}" value={fmt((k as Keyframe)[p.key])} placeholder="–" onchange={(e) => setKey(i, p.key, e.currentTarget.value, p.numeric)} /></td>
											{/each}
											<td>
												{#if i > 0 && i < tr.keyframes.length - 1}
													<button class="btn ghost icon xs" aria-label="Remove keyframe {i + 1}" data-tip="Remove this keyframe" onclick={() => removeKey(i)}><X /></button>
												{/if}
											</td>
										</tr>
									{/each}
								</tbody>
							</table>
						</div>
						{#if unused.length}
							<select class="select sm add-prop" aria-label="Animate another property" value="" onchange={(e) => addProp(e.currentTarget.value as KeyframeProp)}>
								<option value="" disabled>＋ Animate another property…</option>
								{#each unused as p (p.key)}<option value={p.key}>{p.key}</option>{/each}
							</select>
						{/if}
					</div>
				</fieldset>

				<div class="isec">
					<div class="isec-h">Performance</div>
					{#if perf}
						<div class="callout small {perf.class === 'paint' ? 'warning' : perf.class === 'layout' ? 'danger' : 'success'}" data-testid="perf">
							<span class="icon-sm">{#if perf.class === 'compositor'}<Zap />{:else}<Gauge />{/if}</span><span>{perf.note}</span>
						</div>
					{/if}
				</div>

				<div class="isec">
					<div class="isec-h">Reduced motion</div>
					<label class="prop"><span class="k">Fallback</span>
						<select
							aria-label="Reduced motion fallback"
							disabled={locked}
							value={tr.reducedMotion ?? 'opacity'}
							onchange={(e) => {
								const v = e.currentTarget.value as Track['reducedMotion'];
								change(`Set the reduced-motion fallback of ${tr.selector}`, (t) => {
									if (v === 'opacity') delete t.reducedMotion;
									else t.reducedMotion = v;
								});
							}}
						>
							<option value="opacity">Opacity only</option>
							<option value="none">No animation</option>
							<option value="keep">Keep motion</option>
						</select>
					</label>
					<p class="xs subtle">Used when the system asks for reduced motion. Try it with the Reduced motion switch in the top bar.</p>
				</div>
			{/if}
		</div>
	{:else if tab === 'presets'}
		<div class="scroll" role="tabpanel" aria-label="Presets">
			<p class="small muted hint">
				{#if selection || tr}Pick a preset to apply it to <span class="mono">{selection?.selector ?? tr?.selector}</span>. You can tweak it afterwards.{:else}Select an element in the preview, then pick a preset to apply it.{/if}
			</p>
			<div class="presets">
				{#each PRESETS as p (p.id)}
					<button class="preset" data-preset={p.id} data-tip="{p.tip}{p.trigger ? ` · ${triggerInfo(p.trigger).label}` : ''}" disabled={anim.readOnly} onclick={() => preset(p)}>
						<div class="pv {p.cls}" aria-hidden="true">
							{#if p.cls === 'stagger'}
								{#each [0, 1, 2, 3] as i (i)}<span class="blk"></span>{/each}
							{:else if p.cls === 'acc'}
								<span class="blk"></span><span class="blk open"></span><span class="blk"></span>
							{:else if p.cls === 'count'}
								<span class="cnt">128</span>
							{:else if p.cls === 'marq'}
								<div class="track">{#each Array.from({ length: 12 }, (_, i) => i) as i (i)}<span></span>{/each}</div>
							{:else}
								<span class="blk"></span>
							{/if}
						</div>
						<b>{p.name}</b>
					</button>
				{/each}
			</div>
		</div>
	{:else}
		<div class="code-panel" role="tabpanel" aria-label="Code">
			<div class="code-head">
				<div class="seg sm" role="radiogroup" aria-label="File">
					{#each [['css', 'motion.css'], ['js', 'motion.js'], ['json', 'motion.json']] as [v, name] (v)}
						<button role="radio" aria-checked={codeTab === v} class:on={codeTab === v} onclick={() => (codeTab = v as typeof codeTab)}>{name}</button>
					{/each}
				</div>
				{#if anim.saving}<span class="xs subtle">Regenerating…</span>{/if}
			</div>
			{#if anim.custom.size}
				<div class="callout warning small custom-note">
					<span class="icon-sm"><Lock /></span><span><b>{anim.custom.size} custom animation{anim.custom.size === 1 ? '' : 's'}.</b> {[...anim.custom].join(', ')} {anim.custom.size === 1 ? 'was' : 'were'} edited by hand, so {anim.custom.size === 1 ? 'it shows' : 'they show'} as custom code and {anim.custom.size === 1 ? 'is' : 'are'} read-only on the timeline.</span>
				</div>
			{/if}
			<div class="scroll" bind:this={codeBox}>
				<div class="code-lines" data-testid="motion-code">
					{#each code as c, i (i)}
						<div class="cl" class:hl={c.hl}><span class="ln">{i + 1}</span>{c.l}</div>
					{:else}
						<p class="small muted hint">Nothing generated yet.</p>
					{/each}
				</div>
			</div>
		</div>
	{/if}
</aside>

<style>
	.state-row {
		flex-wrap: wrap;
		gap: 4px;
	}
	.state-lbl {
		width: 74px;
	}
	.state-chip {
		font-family: var(--font-mono);
	}
	.inspector {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--surface);
		border-left: 1px solid var(--border);
	}
	.ihead {
		padding: 0 6px 0 8px;
		align-items: center;
	}
	.ihead button[role='tab'] {
		font-size: 12.5px;
		padding: 0 8px;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow: auto;
	}
	.empty {
		padding: 30px 14px;
	}
	.empty b {
		color: var(--text);
	}
	.keys {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 10px;
		align-items: center;
		text-align: left;
		margin-top: 6px;
	}
	.row.center {
		justify-content: center;
	}
	.fs {
		border: 0;
		margin: 0;
		padding: 0;
		min-width: 0;
	}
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
	.isec-h .seg,
	.isec-h .btn {
		text-transform: none;
		letter-spacing: 0;
	}
	.sel-name {
		font-size: 13px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}
	.danger:not(:disabled):hover {
		color: var(--danger);
	}
	.chips {
		flex-wrap: wrap;
		gap: 4px;
	}
	.pgrid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 6px;
	}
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
	.prop .k {
		color: var(--text-3);
		font-size: 11px;
		flex: none;
	}
	.prop input,
	.prop select {
		flex: 1;
		min-width: 0;
		border: 0;
		background: none;
		outline: none;
		font: 12px var(--font);
		padding: 0;
		color: var(--text);
	}
	.prop input.mono {
		font-family: var(--font-mono);
	}
	.prop select {
		cursor: pointer;
	}
	.prop.full {
		grid-column: 1 / -1;
	}
	.kft-wrap {
		overflow-x: auto;
	}
	.kft {
		width: 100%;
		border-collapse: collapse;
		font-size: 11.5px;
	}
	.kft th {
		text-align: left;
		font-weight: 600;
		color: var(--text-3);
		font-size: 10.5px;
		padding: 0 3px 4px;
		white-space: nowrap;
	}
	.kft .unit {
		font-weight: 400;
	}
	.kft td {
		padding: 2px 3px;
	}
	.kft input {
		width: 100%;
		min-width: 44px;
		height: 24px;
		border: 1px solid transparent;
		border-radius: 5px;
		background: var(--surface-2);
		padding: 0 5px;
		font: 11.5px var(--font-mono);
		outline: none;
		color: var(--text);
	}
	.kft input:focus {
		border-color: var(--accent);
		background: var(--surface);
	}
	.kft input[readonly] {
		color: var(--text-3);
	}
	.add-prop {
		height: 28px;
		font-size: 12px;
	}
	.hint {
		padding: 12px 14px 0;
		margin: 0;
	}
	.presets {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 8px;
		padding: 12px 14px;
	}
	.preset {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 7px;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--surface);
		cursor: pointer;
		text-align: left;
		color: var(--text);
		min-width: 0;
	}
	.preset:hover:not(:disabled) {
		border-color: var(--accent);
	}
	.preset b {
		font-size: 12px;
		padding: 0 2px;
	}
	.code-panel {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}
	.code-head {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 10px;
		border-bottom: 1px solid var(--border);
	}
	.custom-note {
		margin: 10px 10px 0;
		padding: 8px 10px;
	}
	.code-lines {
		font: 11.5px/19px var(--font-mono);
		padding: 6px 0 16px;
	}
	.cl {
		display: flex;
		white-space: pre;
		padding-right: 12px;
	}
	.cl .ln {
		width: 34px;
		flex: none;
		text-align: right;
		padding-right: 10px;
		color: var(--text-3);
		user-select: none;
	}
	.cl.hl {
		background: var(--accent-soft);
	}
	.cl.hl .ln {
		color: var(--accent);
		font-weight: 600;
	}

	/* Preset thumbnails: CSS only, looping. */
	.pv {
		height: 58px;
		border-radius: 7px;
		background: var(--surface-2);
		position: relative;
		overflow: hidden;
		display: grid;
		place-items: center;
	}
	.pv .blk {
		width: 34px;
		height: 22px;
		border-radius: 5px;
		background: var(--accent);
	}
	@keyframes pv-fadeup {
		0%,
		15% {
			opacity: 0;
			transform: translateY(14px);
		}
		55%,
		100% {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes pv-scale {
		0%,
		15% {
			opacity: 0;
			transform: scale(0.6);
		}
		55%,
		100% {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes pv-slide {
		0%,
		15% {
			opacity: 0;
			transform: translateX(-26px);
		}
		55%,
		100% {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes pv-mask {
		0%,
		15% {
			clip-path: inset(0 0 100% 0);
		}
		60%,
		100% {
			clip-path: inset(0 0 0 0);
		}
	}
	@keyframes pv-blur {
		0%,
		15% {
			opacity: 0;
			filter: blur(6px);
		}
		60%,
		100% {
			opacity: 1;
			filter: none;
		}
	}
	@keyframes pv-lift {
		0%,
		30% {
			transform: none;
			box-shadow: 0 0 0 rgba(0, 0, 0, 0);
		}
		60%,
		100% {
			transform: translateY(-4px);
			box-shadow: 0 8px 14px rgba(0, 0, 0, 0.25);
		}
	}
	@keyframes pv-press {
		0%,
		30% {
			transform: scale(1);
		}
		42% {
			transform: scale(0.86);
		}
		58% {
			transform: scale(1.06);
		}
		70%,
		100% {
			transform: scale(1);
		}
	}
	@keyframes pv-shimmer {
		from {
			background-position: 120% 0;
		}
		to {
			background-position: -20% 0;
		}
	}
	@keyframes pv-toast {
		0%,
		10% {
			transform: translateY(30px);
			opacity: 0;
		}
		30%,
		75% {
			transform: none;
			opacity: 1;
		}
		90%,
		100% {
			transform: translateY(30px);
			opacity: 0;
		}
	}
	@keyframes pv-modal {
		0%,
		15% {
			transform: scale(0.85);
			opacity: 0;
		}
		45%,
		100% {
			transform: none;
			opacity: 1;
		}
	}
	@keyframes pv-bg {
		0%,
		15% {
			opacity: 0;
		}
		45%,
		100% {
			opacity: 1;
		}
	}
	@keyframes pv-acc {
		0%,
		20% {
			height: 8px;
		}
		55%,
		100% {
			height: 34px;
		}
	}
	@keyframes pv-count {
		0%,
		15% {
			opacity: 0;
			transform: translateY(8px);
		}
		55%,
		100% {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes pv-marq {
		to {
			transform: translateX(-50%);
		}
	}
	.pv.fadeup .blk {
		animation: pv-fadeup 2s ease-out infinite;
	}
	.pv.scale .blk {
		animation: pv-scale 2s cubic-bezier(0.34, 1.56, 0.64, 1) infinite;
	}
	.pv.slide .blk {
		animation: pv-slide 2s cubic-bezier(0.2, 0, 0, 1) infinite;
	}
	.pv.mask .blk {
		width: 46px;
		height: 34px;
		animation: pv-mask 2s cubic-bezier(0.2, 0, 0, 1) infinite;
	}
	.pv.blur .blk {
		animation: pv-blur 2s ease-out infinite;
	}
	.pv.stagger {
		display: flex;
		gap: 5px;
		justify-content: center;
		align-items: center;
	}
	.pv.stagger .blk {
		width: 14px;
		height: 30px;
		animation: pv-fadeup 2s ease-out infinite;
	}
	.pv.stagger .blk:nth-child(2) {
		animation-delay: 0.12s;
	}
	.pv.stagger .blk:nth-child(3) {
		animation-delay: 0.24s;
	}
	.pv.stagger .blk:nth-child(4) {
		animation-delay: 0.36s;
	}
	.pv.lift .blk {
		animation: pv-lift 2s ease-out infinite alternate;
	}
	.pv.press .blk {
		border-radius: 99px;
		width: 44px;
		animation: pv-press 1.6s ease-out infinite;
	}
	.pv.shimmer .blk {
		width: 80%;
		height: 10px;
		border-radius: 4px;
		background: linear-gradient(90deg, var(--surface-3) 30%, var(--surface) 50%, var(--surface-3) 70%);
		background-size: 200% 100%;
		animation: pv-shimmer 1.4s linear infinite;
		box-shadow:
			0 14px 0 var(--surface-3),
			0 -14px 0 var(--surface-3);
	}
	.pv.toast {
		align-items: end;
		padding-bottom: 6px;
	}
	.pv.toast .blk {
		width: 60px;
		height: 14px;
		border-radius: 99px;
		background: var(--text);
		animation: pv-toast 2.4s cubic-bezier(0.2, 0, 0, 1) infinite;
	}
	.pv.modal::before {
		content: '';
		position: absolute;
		inset: 0;
		background: rgba(0, 0, 0, 0.25);
		animation: pv-bg 2s ease-out infinite;
	}
	.pv.modal .blk {
		position: relative;
		width: 50px;
		height: 34px;
		background: var(--surface);
		animation: pv-modal 2s cubic-bezier(0.34, 1.4, 0.64, 1) infinite;
		box-shadow: var(--shadow-md);
	}
	.pv.acc {
		align-content: center;
		gap: 4px;
	}
	.pv.acc .blk {
		width: 70px;
		height: 8px;
		border-radius: 4px;
		background: var(--surface-3);
	}
	.pv.acc .blk.open {
		background: var(--accent-soft);
		border: 1px solid var(--accent);
		animation: pv-acc 2s cubic-bezier(0.2, 0, 0, 1) infinite alternate;
	}
	.pv.count .cnt {
		font: 700 22px var(--font-mono);
		color: var(--accent);
		animation: pv-count 2s ease-out infinite;
	}
	.pv.marq {
		justify-items: start;
	}
	.pv.marq .track {
		display: flex;
		gap: 6px;
		width: max-content;
		animation: pv-marq 3s linear infinite;
	}
	.pv.marq .track span {
		width: 26px;
		height: 14px;
		border-radius: 99px;
		background: var(--accent);
		opacity: 0.7;
	}
	@media (prefers-reduced-motion: reduce) {
		.pv *,
		.pv::before {
			animation-duration: 0s !important;
		}
	}
</style>
