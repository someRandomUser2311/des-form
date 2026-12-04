/**
 * Animate mode state: the motion spec being edited, the scene and track shown,
 * and the playback clock. Edits change the spec here first (the preview follows
 * at once), then motion_write saves motion.json and regenerates motion.css and
 * motion.js; the plan it returns is what the bridge plays.
 */
import { SvelteSet } from 'svelte/reactivity';
import { motionState, motionWrite, type MotionState, type PlanScene } from '#lib/ipc/motion.ts';
import type { MotionPlayTrack } from '#lib/bridge/protocol.ts';
import { applyPreset, easingCss, emptySpec, heldLabel, heldTime, locate, rootOf, sceneLength, stateScene, type HeldState, type MotionSpec, type Preset, type Scene, type Track } from './spec.ts';

export interface AnimateHooks {
	/** Files written by a save (to refresh the code view). */
	onWritten?: (files: string[]) => void;
	onError?: (message: string) => void;
}

/** Timing from the spec over the last saved plan, so drags show before the save returns. */
function overlay(p: PlanScene['tracks'][number], t: Track, scene: Scene): MotionPlayTrack {
	const count = t.iterations === 'infinite' ? null : (t.iterations ?? 1);
	const sameFrames = p.keyframes.length === t.keyframes.length;
	return {
		...p,
		selector: t.selector,
		children: t.stagger?.children ?? null,
		order: t.stagger?.order ?? 'first',
		stepMs: Math.round((t.stagger?.step ?? 0) * 1000),
		delayMs: Math.round((t.delay ?? 0) * 1000),
		durationMs: Math.round(t.duration * 1000),
		iterations: scene.trigger.type === 'loop' && count === 1 ? null : count,
		direction: t.direction ?? 'normal',
		fill: t.fill ?? 'both',
		easing: easingCss(t.easing),
		keyframes: sameFrames ? p.keyframes.map((f, i) => ({ ...f, offset: t.keyframes[i].offset })) : p.keyframes
	};
}

export class Animate {
	state = $state<MotionState | null>(null);
	spec = $state<MotionSpec>(emptySpec());
	sceneId = $state<string | null>(null);
	trackId = $state<string | null>(null);
	hoverTrack = $state<string | null>(null);
	/** Playhead, in seconds. */
	time = $state(0);
	playing = $state(false);
	loop = $state(false);
	speed = $state(1);
	/** Timeline zoom: pixels per second. */
	pps = $state(420);
	reduced = $state(false);
	/** Elements each track animates, as the bridge found them. */
	counts = $state<Record<string, number>>({});
	expanded = new SvelteSet<string>();
	saving = $state(false);
	loadError = $state<string | null>(null);
	/** Scroll the scene's first element into view on the next load (a scene switch). */
	reveal = $state(true);
	/** An interaction state held on an element (AN-9), until restart or another element. */
	held = $state<{ selector: string; state: HeldState } | null>(null);

	private edits = 0;
	private saved = 0;
	private queued: { label: string; regenerate: string[] } | null = null;
	private raf = 0;
	private clock = { now: 0, t: 0 };

	constructor(
		readonly projectId: string,
		private hooks: AnimateHooks = {}
	) {}

	scene = $derived<Scene | null>(this.spec.scenes.find((s) => s.id === this.sceneId) ?? this.spec.scenes[0] ?? null);
	planScene = $derived<PlanScene | null>(this.state?.plan.scenes.find((s) => s.id === this.scene?.id) ?? null);
	track = $derived<Track | null>(this.trackId ? (locate(this.spec, this.trackId)?.track ?? null) : null);
	length = $derived(sceneLength(this.scene, this.counts));
	/** motion.json is broken: nothing can be edited until it's fixed. */
	readOnly = $derived((this.state?.errors.length ?? 0) > 0);
	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- rebuilt whole by $derived, never mutated
	custom = $derived(new Set(this.state?.custom ?? []));

	/** What the bridge plays: the current scene's tracks. */
	playTracks = $derived.by<MotionPlayTrack[]>(() => {
		const scene = this.scene;
		const plan = this.planScene;
		if (!scene || !plan) return [];
		return plan.tracks.flatMap((p) => {
			const t = scene.tracks.find((x) => x.id === p.id);
			return t ? [overlay(p, t, scene)] : [];
		});
	});

	perfOf(id: string) {
		return this.state?.perf.tracks.find((t) => t.id === id) ?? null;
	}
	titleOf(scene: Scene): string {
		return this.state?.plan.scenes.find((s) => s.id === scene.id)?.title ?? scene.name ?? scene.id;
	}

	async load() {
		try {
			const st = await motionState(this.projectId);
			this.adopt(st, true);
			this.loadError = null;
		} catch (e) {
			this.loadError = (e as Error).message;
		}
	}

	private adopt(st: MotionState, spec: boolean) {
		this.state = st;
		if (spec) this.spec = structuredClone(st.spec);
		if (this.sceneId && !this.spec.scenes.some((s) => s.id === this.sceneId)) this.sceneId = null;
		this.sceneId ??= this.spec.scenes[0]?.id ?? null;
		if (this.trackId && !locate(this.spec, this.trackId)) this.trackId = null;
	}

	/** motion.json changed on disk (the agent, the code view, another app). */
	async reloadFromDisk() {
		if (this.edits !== this.saved) return;
		await this.load();
	}

	// ---------------------------------------------------------------- edits

	/** Change the spec now; the preview follows. Call `commit` to save. */
	mutate(fn: (spec: MotionSpec) => void) {
		if (this.readOnly) return;
		fn(this.spec);
		this.edits++;
		this.reveal = false;
	}

	/** Change the spec and save it. */
	edit(label: string, fn: (spec: MotionSpec) => void) {
		if (this.readOnly) return;
		this.mutate(fn);
		void this.commit(label);
	}

	/** Save the spec (motion.json, motion.css, motion.js); saves in flight are queued. */
	async commit(label: string, regenerate: string[] = []) {
		if (this.saving) {
			this.queued = { label, regenerate: [...(this.queued?.regenerate ?? []), ...regenerate] };
			return;
		}
		this.saving = true;
		const at = this.edits;
		try {
			const out = await motionWrite(this.projectId, $state.snapshot(this.spec) as MotionSpec, regenerate, label);
			this.saved = at;
			// Keep newer edits made while this one was saving.
			this.adopt(out.state, at === this.edits);
			if (out.changed.length) this.hooks.onWritten?.(out.changed);
		} catch (e) {
			this.hooks.onError?.(`Couldn't save the animation: ${(e as Error).message}`);
			this.saved = this.edits;
			await this.load();
		} finally {
			this.saving = false;
			const next = this.queued;
			this.queued = null;
			if (next) await this.commit(next.label, next.regenerate);
		}
	}

	/**
	 * Apply a preset to the selected element (or the selected track's element),
	 * save, and play it from the start. Returns a note for the user, or null when
	 * there is nothing to apply it to.
	 */
	async apply(p: Preset, target: { selector: string; hasChildren: boolean } | null): Promise<string | null> {
		const selector = target?.selector ?? this.track?.selector ?? null;
		if (!selector || this.readOnly) return null;
		const before = this.scene?.id;
		let out = { trackId: '', sceneId: '' };
		this.mutate((spec) => {
			out = applyPreset(spec, p, selector, {
				scene: this.scene,
				into: target && target.selector !== this.track?.selector ? null : this.trackId,
				at: this.time,
				hasChildren: target?.hasChildren ?? !!this.track?.stagger
			});
		});
		if (out.sceneId !== before) this.showScene(out.sceneId);
		this.trackId = out.trackId;
		await this.commit(`Applied ${p.name} to ${selector}`);
		this.restart();
		const scene = this.spec.scenes.find((s) => s.id === out.sceneId);
		return `Applied ${p.name} to ${selector}${out.sceneId !== before && scene ? ` · “${this.titleOf(scene)}” scene` : ''}`;
	}

	// ------------------------------------------------------------ selection

	showScene(id: string, keepTime = false) {
		if (id === this.scene?.id) return;
		this.pause();
		this.sceneId = id;
		this.reveal = true;
		if (!keepTime) this.time = 0;
		if (this.trackId && !this.scene?.tracks.some((t) => t.id === this.trackId)) this.trackId = null;
	}

	selectTrack(id: string | null) {
		if (this.held && id !== this.trackId) {
			const at = id ? locate(this.spec, id) : null;
			if (!at || rootOf(at.scene, at.track) !== this.held.selector) this.held = null;
		}
		this.trackId = id;
		const at = id ? locate(this.spec, id) : null;
		if (at && at.scene.id !== this.scene?.id) this.showScene(at.scene.id);
	}

	/**
	 * Hold :hover, :active, :focus or a state class on the selected track's
	 * element (again: release it). Shows the scene that animates that state,
	 * paused where the state rests. Returns a note for the user.
	 */
	hold(state: HeldState): string | null {
		const t = this.track;
		const scene = this.scene;
		if (!t || !scene) return null;
		const label = heldLabel(state);
		if (this.held && heldLabel(this.held.state) === label) {
			this.held = null;
			return null;
		}
		const selector = state.kind === 'class' ? state.target : rootOf(scene, t);
		const found = stateScene(this.spec, selector, state) ?? stateScene(this.spec, t.selector, state);
		this.held = { selector, state };
		if (!found) return `No ${label} animation on ${selector} yet: use “＋ New scene”. Its ${label} styles show in the preview.`;
		if (found.scene.id !== this.scene?.id) this.showScene(found.scene.id);
		this.held = { selector, state };
		this.trackId = found.track.id;
		this.pause();
		this.time = Math.min(this.length, heldTime(found.scene, found.track, this.counts));
		return `Holding ${selector}${label}`;
	}

	// -------------------------------------------------------------- playback

	seek(t: number) {
		this.time = Math.min(this.length, Math.max(0, t));
		if (this.playing) this.clock = { now: performance.now(), t: this.time };
	}

	play() {
		if (this.playing) return;
		if (this.time >= this.length - 0.001) this.time = 0;
		this.playing = true;
		this.clock = { now: performance.now(), t: this.time };
		const tick = () => {
			if (!this.playing) return;
			const now = performance.now();
			let t = this.clock.t + ((now - this.clock.now) / 1000) * this.speed;
			if (t >= this.length) {
				if (this.loop) {
					t = 0;
					this.clock = { now, t: 0 };
				} else {
					t = this.length;
					this.playing = false;
				}
			}
			this.time = t;
			if (this.playing) this.raf = requestAnimationFrame(tick);
		};
		this.raf = requestAnimationFrame(tick);
	}

	pause() {
		this.playing = false;
		cancelAnimationFrame(this.raf);
	}

	toggle() {
		if (this.playing) this.pause();
		else this.play();
	}

	restart() {
		this.held = null;
		this.pause();
		this.time = 0;
		this.play();
	}

	setSpeed(s: number) {
		this.speed = s;
		this.clock = { now: performance.now(), t: this.time };
	}

	destroy() {
		this.pause();
	}
}
