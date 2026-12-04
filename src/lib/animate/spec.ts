/**
 * motion.json v1 as the Animate timeline edits it (mirrors kiln-motion's
 * spec.rs), with the timeline's maths: easing curves, stagger delays, scene
 * length, drag rules, triggers and presets. Times are in seconds.
 */

export type Order = 'first' | 'last' | 'center' | 'random';
export type TriggerKind = 'load' | 'scroll' | 'hover' | 'press' | 'focus' | 'state' | 'loop';
export type Trigger =
	| { type: 'load' }
	| { type: 'scroll'; target?: string; threshold?: number; once?: boolean }
	| { type: 'hover'; target?: string }
	| { type: 'press'; target?: string }
	| { type: 'focus'; target?: string }
	| { type: 'state'; target: string; class: string }
	| { type: 'loop' };
export interface Spring {
	stiffness: number;
	damping: number;
	mass: number;
}
export type Bezier = [number, number, number, number];
export type Easing = string | { cubicBezier: Bezier } | { spring: Spring };
export type Direction = 'normal' | 'reverse' | 'alternate' | 'alternate-reverse';
export type Fill = 'both' | 'none' | 'forwards' | 'backwards';
export type ReducedMotion = 'opacity' | 'none' | 'keep';

export interface Keyframe {
	offset: number;
	opacity?: number;
	x?: number;
	y?: number;
	scale?: number;
	rotate?: number;
	blur?: number;
	clip?: number;
	shadow?: string;
	color?: string;
	background?: string;
	width?: string;
	height?: string;
}
export type KeyframeProp = Exclude<keyof Keyframe, 'offset'>;

export interface Track {
	id: string;
	selector: string;
	stagger?: { children: string; step: number; order?: Order };
	delay?: number;
	duration: number;
	iterations?: number | 'infinite';
	direction?: Direction;
	fill?: Fill;
	easing?: Easing;
	reducedMotion?: ReducedMotion;
	keyframes: Keyframe[];
}
export interface Scene {
	id: string;
	name?: string;
	trigger: Trigger;
	tracks: Track[];
}
export interface MotionSpec {
	version: number;
	scenes: Scene[];
}

// ------------------------------------------------------------------ easing

/** Named curves (kiln-motion `ease::preset`). */
export const BEZIERS: Record<string, Bezier> = {
	linear: [0, 0, 1, 1],
	ease: [0.25, 0.1, 0.25, 1],
	'ease-in': [0.42, 0, 1, 1],
	'ease-out': [0, 0, 0.58, 1],
	'ease-in-out': [0.42, 0, 0.58, 1],
	smooth: [0.2, 0.8, 0.2, 1],
	emphasized: [0.2, 0, 0, 1],
	overshoot: [0.34, 1.56, 0.64, 1]
};
/** The easing chips the inspector offers. */
export const EASE_CHIPS = ['ease-out', 'smooth', 'emphasized', 'overshoot', 'linear'] as const;
export const DEFAULT_SPRING: Spring = { stiffness: 300, damping: 20, mass: 1 };

export const isSpring = (e: Easing | undefined): e is { spring: Spring } => typeof e === 'object' && 'spring' in e;
/** The cubic-bezier behind an easing (springs: null). */
export function bezierOf(e: Easing | undefined): Bezier | null {
	if (e === undefined) return BEZIERS.smooth;
	if (typeof e === 'string') return BEZIERS[e] ?? BEZIERS.smooth;
	return 'cubicBezier' in e ? e.cubicBezier : null;
}

/** A number for CSS: at most 3 decimals, no trailing zeros (kiln-motion `num`). */
export function num(v: number): string {
	const r = Math.round(v * 1000) / 1000;
	return String(Object.is(r, -0) ? 0 : r);
}

/** "smooth", "spring 260/22/1" or "custom" (kiln-motion `ease::label`). */
export function easeLabel(e: Easing | undefined): string {
	if (e === undefined) return 'smooth';
	if (typeof e === 'string') return e;
	if ('spring' in e) return `spring ${num(e.spring.stiffness)}/${num(e.spring.damping)}/${num(e.spring.mass)}`;
	for (const [name, v] of Object.entries(BEZIERS)) {
		if (v.every((n, i) => Math.abs(n - e.cubicBezier[i]) < 0.005)) return name;
	}
	return 'custom';
}

export const SPRING_SAMPLES = 32;
const springCache = new Map<string, { pts: number[]; settle: number }>();
/** The spring sampled at 33 points up to its settle time (kiln-motion `spring_samples`). */
export function springSamples(s: Spring): { pts: number[]; settle: number } {
	const key = `${s.stiffness}/${s.damping}/${s.mass}`;
	const hit = springCache.get(key);
	if (hit) return hit;
	const dt = 1 / 1000;
	let x = 0;
	let v = 0;
	let t = 0;
	let still = 0;
	let settle = 0;
	const raw = [0];
	while (t < 3) {
		const a = (-s.stiffness * (x - 1) - s.damping * v) / s.mass;
		v += a * dt;
		x += v * dt;
		t += dt;
		raw.push(x);
		if (Math.abs(x - 1) < 0.002 && Math.abs(v) < 0.02) {
			still += dt;
			if (still > 0.04) {
				settle = t;
				break;
			}
		} else still = 0;
	}
	if (settle === 0) settle = t;
	const last = raw.length - 1;
	const pts: number[] = [];
	for (let i = 0; i <= SPRING_SAMPLES; i++) {
		pts.push(i === 0 ? 0 : i === SPRING_SAMPLES ? 1 : raw[Math.round((i / SPRING_SAMPLES) * last)]);
	}
	const out = { pts, settle };
	springCache.set(key, out);
	return out;
}

/** The CSS timing function the generated code uses. */
export function easingCss(e: Easing | undefined): string {
	if (isSpring(e)) return `linear(${springSamples(e.spring).pts.map(num).join(', ')})`;
	if (typeof e === 'string' && ['linear', 'ease', 'ease-in', 'ease-out', 'ease-in-out'].includes(e)) return e;
	const b = bezierOf(e) ?? BEZIERS.smooth;
	return `cubic-bezier(${b.map(num).join(', ')})`;
}

/** [x, y] points along the curve, for drawing it. */
export function easeSamples(e: Easing | undefined, n = 24): [number, number][] {
	if (isSpring(e)) return springSamples(e.spring).pts.map((y, i, a) => [i / (a.length - 1), y]);
	const [x1, y1, x2, y2] = bezierOf(e) ?? BEZIERS.smooth;
	const out: [number, number][] = [];
	for (let i = 0; i <= n; i++) {
		const s = i / n;
		const u = 1 - s;
		out.push([3 * u * u * s * x1 + 3 * u * s * s * x2 + s ** 3, 3 * u * u * s * y1 + 3 * u * s * s * y2 + s ** 3]);
	}
	return out;
}

/** SVG polyline points for the small easing glyph on a track row (22×14). */
export const glyphPoints = (e: Easing | undefined) =>
	easeSamples(e, 14)
		.map(([x, y]) => `${(1 + x * 20).toFixed(1)},${(12 - y * 10).toFixed(1)}`)
		.join(' ');

/**
 * The duration that lets a spring settle: its settle time, stretched when the
 * spring only runs from the middle keyframe on (a press: down, then spring back).
 */
export function springDuration(s: Spring, keyframes: Keyframe[]): number {
	const settle = springSamples(s).settle;
	const d = keyframes.length === 3 ? settle / (1 - keyframes[1].offset) : settle;
	return Math.round(Math.min(20, Math.max(0.05, d)) * 100) / 100;
}

// ---------------------------------------------------------------- timeline

/** Stagger position of child `i` of `n`: the same as kmOrder in motion.js. */
export function orderIndex(i: number, n: number, order: Order = 'first'): number {
	if (order === 'last') return n - 1 - i;
	if (order === 'center') return Math.abs(i - (n - 1) / 2);
	if (order === 'random') {
		const p = [...Array(n).keys()];
		let s = (Math.imul(n, 2654435761) ^ 0x9e3779b9) >>> 0;
		for (let k = n - 1; k > 0; k--) {
			s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
			const j = s % (k + 1);
			[p[k], p[j]] = [p[j], p[k]];
		}
		return p.indexOf(i);
	}
	return i;
}

/** When child `i` of `n` starts. */
export const childDelay = (t: Track, i: number, n: number) => (t.delay ?? 0) + (t.stagger ? orderIndex(i, n, t.stagger.order) * t.stagger.step : 0);

/** How long one run of the track lasts (finite repeats are counted). */
export const runLength = (t: Track) => t.duration * (typeof t.iterations === 'number' && t.iterations > 1 ? t.iterations : 1);

/** When the track's last element finishes, for `n` animated elements. */
export function trackEnd(t: Track, n: number): number {
	const count = Math.max(1, n);
	let last = 0;
	for (let i = 0; i < count; i++) last = Math.max(last, childDelay(t, i, count));
	return last + runLength(t);
}

/** Scene length shown on the ruler: the last track's end plus a little air, in tenths. */
export function sceneLength(scene: Scene | null, counts: Record<string, number>): number {
	if (!scene) return 1;
	const end = Math.max(0, ...scene.tracks.map((t) => trackEnd(t, counts[t.id] ?? 1)));
	return Math.max(0.6, Math.ceil((end + 0.2) * 10) / 10);
}

export const snap = (v: number) => Math.round(v * 100) / 100;

/** Timing of a track at the start of a drag. */
export interface DragStart {
	delay: number;
	duration: number;
	offset: number;
}
export const dragStart = (t: Track, key = 0): DragStart => ({ delay: t.delay ?? 0, duration: t.duration, offset: t.keyframes[key]?.offset ?? 0 });

/** Dragging the bar moves the delay (snapped to 10 ms). */
export function dragBar(t: Track, from: DragStart, dt: number) {
	t.delay = Math.max(0, snap(from.delay + dt));
}

/**
 * Dragging a keyframe diamond: the first moves the start (delay and duration
 * together, so the end stays put), the last the duration, and the ones between
 * their offset, kept 2% from their neighbours.
 */
export function dragKey(t: Track, i: number, from: DragStart, dt: number) {
	const n = t.keyframes.length - 1;
	if (i === 0) {
		const nd = Math.max(0, Math.min(snap(from.delay + dt), from.delay + from.duration - 0.05));
		t.duration = snap(from.duration - (nd - from.delay));
		t.delay = nd;
	} else if (i === n) {
		t.duration = Math.min(20, Math.max(0.05, snap(from.duration + dt)));
	} else {
		const lo = t.keyframes[i - 1].offset + 0.02;
		const hi = t.keyframes[i + 1].offset - 0.02;
		t.keyframes[i].offset = Math.min(hi, Math.max(lo, Math.round((from.offset + dt / t.duration) * 1000) / 1000));
	}
}

// ---------------------------------------------------------------- triggers

export const TRIGGERS: { kind: TriggerKind; label: string; icon: string; note: string }[] = [
	{ kind: 'load', label: 'Page load', icon: '▶', note: 'Plays once when the page loads.' },
	{ kind: 'scroll', label: 'Scroll into view', icon: '↧', note: 'Starts when the element scrolls into view (IntersectionObserver, once).' },
	{ kind: 'hover', label: 'Hover', icon: '◎', note: 'A CSS transition: it reverses on its own when the pointer leaves.' },
	{ kind: 'press', label: 'Press', icon: '●', note: 'Web Animations API on pointer down, so it can interrupt and restart cleanly.' },
	{ kind: 'focus', label: 'Focus', icon: '◌', note: 'A CSS transition on :focus-visible (keyboard focus).' },
	{ kind: 'state', label: 'State change', icon: '◆', note: 'Runs while the class is on the element and plays backwards when it is removed.' },
	{ kind: 'loop', label: 'Loop', icon: '↻', note: 'Repeats forever from page load.' }
];
export const triggerInfo = (kind: string) => TRIGGERS.find((t) => t.kind === kind) ?? TRIGGERS[0];

export function makeTrigger(kind: TriggerKind, target: string): Trigger {
	switch (kind) {
		case 'scroll':
			return { type: 'scroll' };
		case 'hover':
		case 'press':
		case 'focus':
			return { type: kind, target };
		case 'state':
			return { type: 'state', target, class: 'is-open' };
		default:
			return { type: kind };
	}
}

const targetOf = (t: Trigger) => ('target' in t ? t.target : undefined);

/** An id like `hover-cta-primary` not used by any other scene or track. */
export function uniqueId(spec: MotionSpec, base: string): string {
	const used = new Set(spec.scenes.flatMap((s) => [s.id, ...s.tracks.map((t) => t.id)]));
	const stem =
		base
			.toLowerCase()
			.replace(/[^a-z0-9]+/g, '-')
			.replace(/^-+|-+$/g, '')
			.slice(0, 32) || 'motion';
	if (!used.has(stem)) return stem;
	for (let i = 2; ; i++) if (!used.has(`${stem}-${i}`)) return `${stem}-${i}`;
}

/**
 * The scene a track on `selector` with trigger `kind` belongs in: one with that
 * trigger aimed at the element (or, for page load, scroll and loop, any), or a
 * new one, which is added to the spec.
 */
export function sceneFor(spec: MotionSpec, kind: TriggerKind, selector: string): Scene {
	const shared = kind === 'load' || kind === 'loop' || kind === 'scroll';
	const found =
		spec.scenes.find((s) => s.trigger.type === kind && targetOf(s.trigger) === selector) ??
		(shared ? spec.scenes.find((s) => s.trigger.type === kind && !targetOf(s.trigger)) : undefined);
	if (found) return found;
	spec.scenes.push({ id: uniqueId(spec, shared ? kind : `${kind}-${selector}`), trigger: makeTrigger(kind, selector), tracks: [] });
	// Read it back: under Svelte's $state the array holds a proxy of the object, not the object.
	return spec.scenes[spec.scenes.length - 1];
}

/** Where a track is: its scene and index. */
export function locate(spec: MotionSpec, trackId: string): { scene: Scene; index: number; track: Track } | null {
	for (const scene of spec.scenes) {
		const index = scene.tracks.findIndex((t) => t.id === trackId);
		if (index >= 0) return { scene, index, track: scene.tracks[index] };
	}
	return null;
}

// ------------------------------------------------------------ preview state (AN-9)

/** A state to hold on an element: a pseudo-class, or a class for a state scene. */
export type HeldState = { kind: 'hover' | 'active' | 'focus' } | { kind: 'class'; cls: string; target: string };

const STATE_TRIGGER = { hover: 'hover', active: 'press', focus: 'focus' } as const;

/** The element a track is about: its scene's trigger target, else its selector. */
export function rootOf(scene: Scene, t: Track): string {
	const tr = scene.trigger as { target?: string };
	return tr.target || t.selector;
}

/** State classes of state scenes on this element (chips next to :hover, :active, :focus). */
export function stateClasses(spec: MotionSpec, selector: string): { cls: string; target: string }[] {
	const out: { cls: string; target: string }[] = [];
	for (const sc of spec.scenes) {
		if (sc.trigger.type !== 'state') continue;
		const { target, class: cls } = sc.trigger;
		if ((target === selector || sc.tracks.some((t) => t.selector === selector)) && !out.some((o) => o.cls === cls)) out.push({ cls, target });
	}
	return out;
}

/**
 * The scene and track that animate `selector` in this state, if any: a hover
 * scene for :hover, press for :active, focus for :focus, the state scene for a class.
 */
export function stateScene(spec: MotionSpec, selector: string, held: HeldState): { scene: Scene; track: Track } | null {
	for (const sc of spec.scenes) {
		const ok = held.kind === 'class' ? sc.trigger.type === 'state' && sc.trigger.class === held.cls : sc.trigger.type === STATE_TRIGGER[held.kind];
		if (!ok) continue;
		const track = sc.tracks.find((t) => t.selector === selector || rootOf(sc, t) === selector);
		if (track) return { scene: sc, track };
	}
	return null;
}

/**
 * Where to hold the playhead for a state: a press peaks at its middle keyframe
 * (it springs back on release), the others rest at their end.
 */
export function heldTime(scene: Scene, track: Track, counts: Record<string, number>): number {
	if (scene.trigger.type === 'press' && track.keyframes.length > 2) {
		const mid = track.keyframes[Math.floor(track.keyframes.length / 2)];
		return snap((track.delay ?? 0) + mid.offset * track.duration);
	}
	return snap(trackEnd(track, counts[track.id] ?? 1));
}

export const heldLabel = (h: HeldState) => (h.kind === 'class' ? `.${h.cls}` : `:${h.kind}`);

/** Move a track to a scene with another trigger; empty scenes are dropped. Returns the scene. */
export function moveTrack(spec: MotionSpec, trackId: string, kind: TriggerKind): Scene | null {
	const at = locate(spec, trackId);
	if (!at) return null;
	if (at.scene.trigger.type === kind) return at.scene;
	at.scene.tracks.splice(at.index, 1);
	const target = sceneFor(spec, kind, at.track.selector);
	target.tracks.push(at.track);
	spec.scenes = spec.scenes.filter((s) => s.tracks.length > 0 || s === target);
	return target;
}

export function removeTrack(spec: MotionSpec, trackId: string) {
	const at = locate(spec, trackId);
	if (!at) return;
	at.scene.tracks.splice(at.index, 1);
}

/** Add a keyframe halfway between the last two. */
export function addKeyframe(t: Track) {
	const n = t.keyframes.length;
	const a = t.keyframes[n - 2];
	const b = t.keyframes[n - 1];
	const mid: Keyframe = { ...b, offset: Math.round(((a.offset + b.offset) / 2) * 100) / 100 };
	if (mid.scale !== undefined) mid.scale = Math.round(((a.scale ?? 1) + 0.04) * 100) / 100;
	t.keyframes.splice(n - 1, 0, mid);
}

/** Properties shown as keyframe columns, in this order. */
export const KEY_PROPS: { key: KeyframeProp; unit: string; numeric: boolean }[] = [
	{ key: 'opacity', unit: '', numeric: true },
	{ key: 'x', unit: 'px', numeric: true },
	{ key: 'y', unit: 'px', numeric: true },
	{ key: 'scale', unit: '', numeric: true },
	{ key: 'rotate', unit: '°', numeric: true },
	{ key: 'blur', unit: 'px', numeric: true },
	{ key: 'clip', unit: '%', numeric: true },
	{ key: 'shadow', unit: '', numeric: false },
	{ key: 'color', unit: '', numeric: false },
	{ key: 'background', unit: '', numeric: false },
	{ key: 'width', unit: '', numeric: false },
	{ key: 'height', unit: '', numeric: false }
];
export const usedProps = (t: Track) => KEY_PROPS.filter((p) => t.keyframes.some((k) => k[p.key] !== undefined));

/** A selector for an element of the page: its id, else its first class, else its tag. */
export function selectorFor(el: { tag: string; htmlId?: string | null; classes: string[] }): string {
	const ok = (s: string) => /^-?[_a-zA-Z][\w-]*$/.test(s);
	if (el.htmlId && ok(el.htmlId)) return `#${el.htmlId}`;
	const c = el.classes.find(ok);
	return c ? `.${c}` : el.tag;
}

// ----------------------------------------------------------------- presets

export interface Preset {
	id: string;
	name: string;
	/** Thumbnail style (`.pv.<cls>`). */
	cls: string;
	duration: number;
	easing: Easing;
	keyframes: Keyframe[];
	/** Scene trigger the preset needs; otherwise it goes in the current scene. */
	trigger?: TriggerKind;
	/** Animate the element's children one after another. */
	stagger?: number;
	iterations?: number | 'infinite';
	direction?: Direction;
	tip: string;
}

const SOFT = '0 0 0 rgba(0, 0, 0, 0)';
export const PRESETS: Preset[] = [
	{ id: 'fadeup', name: 'Fade up', cls: 'fadeup', duration: 0.5, easing: 'smooth', keyframes: [{ offset: 0, opacity: 0, y: 16 }, { offset: 1, opacity: 1, y: 0 }], tip: 'Rises 16px while fading in' },
	{ id: 'scale', name: 'Scale in', cls: 'scale', duration: 0.45, easing: 'overshoot', keyframes: [{ offset: 0, opacity: 0, scale: 0.85 }, { offset: 1, opacity: 1, scale: 1 }], tip: 'Grows from 85% with a little overshoot' },
	{ id: 'slide', name: 'Slide in', cls: 'slide', duration: 0.5, easing: 'emphasized', keyframes: [{ offset: 0, opacity: 0, x: -32 }, { offset: 1, opacity: 1, x: 0 }], tip: 'Slides in from the left' },
	{ id: 'mask', name: 'Mask reveal', cls: 'mask', duration: 0.9, easing: 'emphasized', keyframes: [{ offset: 0, clip: 100 }, { offset: 1, clip: 0 }], tip: 'Wipes in from the top (clip-path: repaints)' },
	{ id: 'blur', name: 'Blur in', cls: 'blur', duration: 0.6, easing: 'smooth', keyframes: [{ offset: 0, opacity: 0, blur: 8 }, { offset: 1, opacity: 1, blur: 0 }], tip: 'Comes into focus (filter: repaints)' },
	{ id: 'stagger', name: 'Stagger list', cls: 'stagger', duration: 0.45, easing: 'smooth', stagger: 0.08, keyframes: [{ offset: 0, opacity: 0, y: 14 }, { offset: 1, opacity: 1, y: 0 }], tip: "The element's children fade up one after another" },
	{ id: 'lift', name: 'Hover lift', cls: 'lift', duration: 0.16, easing: 'ease-out', trigger: 'hover', keyframes: [{ offset: 0, y: 0, shadow: SOFT }, { offset: 1, y: -3, shadow: '0 10px 22px rgba(0, 0, 0, 0.18)' }], tip: 'Rises with a shadow while hovered' },
	{ id: 'press', name: 'Button press', cls: 'press', duration: 0.6, easing: { spring: { stiffness: 420, damping: 14, mass: 1 } }, trigger: 'press', keyframes: [{ offset: 0, scale: 1 }, { offset: 0.2, scale: 0.95 }, { offset: 1, scale: 1 }], tip: 'Squashes on press and springs back' },
	{ id: 'shimmer', name: 'Skeleton shimmer', cls: 'shimmer', duration: 1.4, easing: 'linear', trigger: 'loop', iterations: 'infinite', keyframes: [{ offset: 0, opacity: 0.55 }, { offset: 0.5, opacity: 1 }, { offset: 1, opacity: 0.55 }], tip: 'Pulses while content loads' },
	{ id: 'toast', name: 'Toast in', cls: 'toast', duration: 0.4, easing: 'emphasized', keyframes: [{ offset: 0, opacity: 0, y: 24 }, { offset: 1, opacity: 1, y: 0 }], tip: 'Pops up from below' },
	{ id: 'modal', name: 'Modal open', cls: 'modal', duration: 0.35, easing: { spring: { stiffness: 360, damping: 24, mass: 1 } }, keyframes: [{ offset: 0, opacity: 0, scale: 0.92 }, { offset: 1, opacity: 1, scale: 1 }], tip: 'Scales up on a soft spring' },
	{ id: 'acc', name: 'Accordion', cls: 'acc', duration: 0.3, easing: 'emphasized', trigger: 'state', keyframes: [{ offset: 0, opacity: 0, y: -6 }, { offset: 1, opacity: 1, y: 0 }], tip: 'Drops open while the element has .is-open' },
	{ id: 'count', name: 'Number count-up', cls: 'count', duration: 1.2, easing: 'ease-out', keyframes: [{ offset: 0, opacity: 0, y: 8 }, { offset: 1, opacity: 1, y: 0 }], tip: 'Fades the number in; counting itself needs a script, so ask the agent' },
	{ id: 'marq', name: 'Marquee', cls: 'marq', duration: 8, easing: 'linear', trigger: 'loop', iterations: 'infinite', keyframes: [{ offset: 0, x: 0 }, { offset: 1, x: -200 }], tip: 'Scrolls sideways forever' }
];

/**
 * Apply a preset to `selector`: into the track `into` when it's on that element
 * and the trigger fits, else a new track (in `scene`, or the scene the preset's
 * trigger needs). Returns the track's id.
 */
export function applyPreset(
	spec: MotionSpec,
	p: Preset,
	selector: string,
	opts: { scene: Scene | null; into: string | null; at: number; hasChildren: boolean }
): { trackId: string; sceneId: string } {
	const kind: TriggerKind = p.trigger ?? opts.scene?.trigger.type ?? 'load';
	const existing = opts.into ? locate(spec, opts.into) : null;
	let scene: Scene;
	let track: Track;
	if (existing && existing.track.selector === selector && existing.scene.trigger.type === kind) {
		scene = existing.scene;
		track = existing.track;
	} else {
		scene = opts.scene && opts.scene.trigger.type === kind && spec.scenes.includes(opts.scene) ? opts.scene : sceneFor(spec, kind, selector);
		scene.tracks.push({ id: uniqueId(spec, `${selector}-${p.id}`), selector, delay: kind === 'load' || kind === 'scroll' ? snap(opts.at) : 0, duration: p.duration, keyframes: [] });
		track = scene.tracks[scene.tracks.length - 1];
	}
	track.duration = p.duration;
	track.easing = structuredClone(p.easing);
	track.keyframes = structuredClone(p.keyframes);
	if (p.iterations !== undefined) track.iterations = p.iterations;
	else delete track.iterations;
	if (p.direction) track.direction = p.direction;
	if (p.stagger && opts.hasChildren) track.stagger = { children: '*', step: p.stagger };
	else delete track.stagger;
	return { trackId: track.id, sceneId: scene.id };
}

/** A fresh, empty spec. */
export const emptySpec = (): MotionSpec => ({ version: 1, scenes: [] });
