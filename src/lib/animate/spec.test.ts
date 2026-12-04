import { describe, expect, it } from 'vitest';
import {
	PRESETS,
	applyPreset,
	childDelay,
	dragBar,
	dragKey,
	dragStart,
	heldLabel,
	heldTime,
	easeLabel,
	easingCss,
	moveTrack,
	num,
	orderIndex,
	sceneLength,
	selectorFor,
	springDuration,
	springSamples,
	stateClasses,
	stateScene,
	trackEnd,
	uniqueId,
	type MotionSpec,
	type Track
} from './spec.ts';

const cards = (): Track => ({
	id: 'cards',
	selector: '.features',
	stagger: { children: '.card', step: 0.1 },
	duration: 0.5,
	keyframes: [
		{ offset: 0, opacity: 0, y: 24 },
		{ offset: 1, opacity: 1, y: 0 }
	]
});

describe('easing', () => {
	it('matches kiln-motion for springs, labels and CSS', () => {
		const { pts, settle } = springSamples({ stiffness: 420, damping: 14, mass: 1 });
		expect(pts).toHaveLength(33);
		expect([pts[0], pts[32]]).toEqual([0, 1]);
		expect(Math.max(...pts)).toBeGreaterThan(1.1);
		expect(settle).toBeGreaterThan(0.2);
		expect(easingCss({ spring: { stiffness: 420, damping: 14, mass: 1 } })).toMatch(/^linear\(0, /);
		expect(easingCss('overshoot')).toBe('cubic-bezier(0.34, 1.56, 0.64, 1)');
		expect(easingCss('ease-out')).toBe('ease-out');
		expect(easeLabel({ cubicBezier: [0.2, 0, 0, 1] })).toBe('emphasized');
		expect(easeLabel({ cubicBezier: [0.1, 0.2, 0.3, 0.4] })).toBe('custom');
		expect(easeLabel({ spring: { stiffness: 260, damping: 22, mass: 1 } })).toBe('spring 260/22/1');
		expect(num(0.1 + 0.2)).toBe('0.3');
	});

	it('fits the duration to the spring', () => {
		const s = { stiffness: 420, damping: 14, mass: 1 };
		const two = springDuration(s, [{ offset: 0 }, { offset: 1 }]);
		const three = springDuration(s, [{ offset: 0 }, { offset: 0.2 }, { offset: 1 }]);
		expect(two).toBeCloseTo(springSamples(s).settle, 1);
		expect(three).toBeGreaterThan(two);
	});
});

describe('timeline maths', () => {
	it('orders staggered children like kmOrder / stagger_index', () => {
		const idx = (o: 'first' | 'last' | 'center' | 'random') => [0, 1, 2, 3, 4].map((i) => orderIndex(i, 5, o));
		expect(idx('first')).toEqual([0, 1, 2, 3, 4]);
		expect(idx('last')).toEqual([4, 3, 2, 1, 0]);
		expect(idx('center')).toEqual([2, 1, 0, 1, 2]);
		// Pinned in kiln-motion plan.rs too.
		expect(idx('random')).toEqual([2, 4, 3, 1, 0]);
	});

	it('computes child delays, track ends and the scene length', () => {
		const t = cards();
		expect(childDelay(t, 2, 3)).toBeCloseTo(0.2);
		expect(trackEnd(t, 3)).toBeCloseTo(0.7);
		const scene = { id: 's', trigger: { type: 'load' as const }, tracks: [t] };
		expect(sceneLength(scene, { cards: 3 })).toBe(0.9);
		expect(sceneLength({ ...scene, tracks: [] }, {})).toBe(0.6);
	});

	it('drags bars and diamonds with the design rules', () => {
		const t: Track = { ...cards(), delay: 0.2, keyframes: [{ offset: 0 }, { offset: 0.5 }, { offset: 1 }] };
		dragBar(t, dragStart(t), 0.123);
		expect(t.delay).toBe(0.32);
		dragBar(t, dragStart(t), -5);
		expect(t.delay).toBe(0);

		const a: Track = { ...cards(), delay: 0.2 };
		dragKey(a, 0, dragStart(a, 0), 0.1);
		expect([a.delay, a.duration]).toEqual([0.3, 0.4]); // the end stays at 0.7
		dragKey(a, 0, dragStart(a, 0), 5);
		expect(a.duration).toBeCloseTo(0.05);

		const b: Track = { ...cards(), delay: 0 };
		dragKey(b, 1, dragStart(b, 1), 0.25);
		expect(b.duration).toBe(0.75);

		const c: Track = { ...cards(), duration: 1, keyframes: [{ offset: 0 }, { offset: 0.5 }, { offset: 1 }] };
		dragKey(c, 1, dragStart(c, 1), 0.2);
		expect(c.keyframes[1].offset).toBe(0.7);
		dragKey(c, 1, dragStart(c, 1), 5);
		expect(c.keyframes[1].offset).toBe(0.98);
	});
});

describe('editing the spec', () => {
	it('moves a track to a scene for its new trigger, and drops empty scenes', () => {
		const spec: MotionSpec = { version: 1, scenes: [{ id: 'load', trigger: { type: 'load' }, tracks: [cards()] }] };
		const s = moveTrack(spec, 'cards', 'hover');
		expect(s?.trigger).toEqual({ type: 'hover', target: '.features' });
		expect(spec.scenes.map((x) => x.id)).toEqual(['hover-features']);
		moveTrack(spec, 'cards', 'scroll');
		expect(spec.scenes).toHaveLength(1);
		expect(spec.scenes[0].trigger).toEqual({ type: 'scroll' });
	});

	it('applies presets, making the scene a trigger needs', () => {
		expect(PRESETS).toHaveLength(14);
		const spec: MotionSpec = { version: 1, scenes: [{ id: 'load', trigger: { type: 'load' }, tracks: [] }] };
		const press = PRESETS.find((p) => p.id === 'press')!;
		const out = applyPreset(spec, press, '.cta', { scene: spec.scenes[0], into: null, at: 0.3, hasChildren: false });
		expect(out.sceneId).toBe('press-cta');
		const tr = spec.scenes[1].tracks[0];
		expect(tr).toMatchObject({ selector: '.cta', delay: 0, duration: 0.6, easing: { spring: { stiffness: 420, damping: 14, mass: 1 } } });

		const stagger = PRESETS.find((p) => p.id === 'stagger')!;
		const s2 = applyPreset(spec, stagger, '.features', { scene: spec.scenes[0], into: null, at: 0.25, hasChildren: true });
		const t2 = spec.scenes[0].tracks[0];
		expect([s2.sceneId, t2.delay, t2.stagger]).toEqual(['load', 0.25, { children: '*', step: 0.08 }]);
		// Applying another preset to the selected track replaces its motion.
		applyPreset(spec, PRESETS[0], '.features', { scene: spec.scenes[0], into: t2.id, at: 0, hasChildren: true });
		expect(spec.scenes[0].tracks).toHaveLength(1);
		expect(t2.stagger).toBeUndefined();
	});

	it('makes ids and selectors', () => {
		const spec: MotionSpec = { version: 1, scenes: [{ id: 'load', trigger: { type: 'load' }, tracks: [cards()] }] };
		expect(uniqueId(spec, 'cards')).toBe('cards-2');
		expect(uniqueId(spec, '.hero-title fade')).toBe('hero-title-fade');
		expect(selectorFor({ tag: 'h1', htmlId: null, classes: ['title', 'big'] })).toBe('.title');
		expect(selectorFor({ tag: 'section', htmlId: 'pricing', classes: [] })).toBe('#pricing');
		expect(selectorFor({ tag: 'p', htmlId: null, classes: ['md:flex'] })).toBe('p');
	});
});

describe('held states', () => {
	const press: Track = { id: 'press', selector: '.button', duration: 0.3, keyframes: [{ offset: 0, scale: 1 }, { offset: 0.5, scale: 0.95 }, { offset: 1, scale: 1 }] };
	const hover: Track = { id: 'lift', selector: '.button', duration: 0.2, keyframes: [{ offset: 0, y: 0 }, { offset: 1, y: -2 }] };
	const open: Track = { id: 'open', selector: '.menu', duration: 0.4, keyframes: [{ offset: 0, opacity: 0 }, { offset: 1, opacity: 1 }] };
	const spec: MotionSpec = {
		version: 1,
		scenes: [
			{ id: 'hover', trigger: { type: 'hover', target: '.button' }, tracks: [hover] },
			{ id: 'press', trigger: { type: 'press', target: '.button' }, tracks: [press] },
			{ id: 'open', trigger: { type: 'state', target: '.nav', class: 'is-open' }, tracks: [open] }
		]
	} as MotionSpec;

	it('finds the scene for a held state and where to hold it', () => {
		const h = stateScene(spec, '.button', { kind: 'hover' })!;
		expect(h.track.id).toBe('lift');
		expect(heldTime(h.scene, h.track, {})).toBeCloseTo(0.2);
		const p = stateScene(spec, '.button', { kind: 'active' })!;
		expect(heldTime(p.scene, p.track, {})).toBeCloseTo(0.15);
		expect(stateScene(spec, '.button', { kind: 'focus' })).toBeNull();
		expect(stateScene(spec, '.menu', { kind: 'class', cls: 'is-open', target: '.nav' })?.track.id).toBe('open');
	});

	it('lists state classes and labels', () => {
		expect(stateClasses(spec, '.nav')).toEqual([{ cls: 'is-open', target: '.nav' }]);
		expect(stateClasses(spec, '.button')).toEqual([]);
		expect(heldLabel({ kind: 'hover' })).toBe(':hover');
		expect(heldLabel({ kind: 'class', cls: 'is-open', target: '.nav' })).toBe('.is-open');
	});
});
