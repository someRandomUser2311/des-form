/**
 * Messages between the Studio (parent window) and the bridge script injected into
 * the sandboxed preview iframe. They travel over a MessagePort handed to the
 * bridge in a one-time handshake. Everything the bridge sends is untrusted: the
 * previewed page runs in the same realm as the bridge and could forge messages.
 */

export const BRIDGE_VERSION = 2;

/** Handshake posted to the iframe window, with the port as transfer. */
export interface ConnectMessage {
	kiln: 'connect';
	version: number;
}

export interface Rect {
	x: number;
	y: number;
	w: number;
	h: number;
}

/** Select elements, use the page as a visitor, or leave comments (text can be selected). */
export type PreviewMode = 'select' | 'interact' | 'comment';

/**
 * An element the page's own script created: no `data-od-id`, so the bridge
 * gives it a session id (`r3`) and describes it (requirements SM-2).
 */
export interface RuntimeInfo {
	tag: string;
	classes: string[];
	/** Finds it in the live page (no preview-only attributes). */
	selector: string;
	/** Outer HTML snapshot, cut at 4000 characters; empty on hover. */
	html: string;
	/** Nearest ancestor with source, e.g. `e12`. */
	anchorId: string | null;
}

/** Computed styles the Inspector shows (CSS property → value). */
export const INSPECT_PROPS = [
	'display',
	'position',
	'box-sizing',
	'width',
	'height',
	'margin',
	'padding',
	'gap',
	'flex-direction',
	'justify-content',
	'align-items',
	'grid-template-columns',
	'font-family',
	'font-size',
	'font-weight',
	'line-height',
	'letter-spacing',
	'text-align',
	'color',
	'background-color',
	'background-image',
	'border',
	'border-radius',
	'box-shadow',
	'opacity',
	'overflow',
	'z-index'
] as const;
export type InspectProp = (typeof INSPECT_PROPS)[number];

/** Keys the preview passes up when it has focus (select mode, not editing). */
export const FORWARDED_KEYS = ['Enter', 'Tab', 'Escape', 'Backspace', 'Delete', 'z', 'Z', 'd', 'D', 'ArrowUp', 'ArrowDown'] as const;

/** Parent → bridge */
export type ToBridge =
	| { type: 'setMode'; mode: PreviewMode }
	| { type: 'select'; ids: string[] }
	/** Also report rects for these elements (comment pins). */
	| { type: 'track'; ids: string[] }
	/** Outline this element as if hovered (from the Layers list), or clear. */
	| { type: 'highlight'; id: string | null }
	/** Scroll the element into view if it isn't. */
	| { type: 'reveal'; id: string }
	/** Ask for computed styles and details; answered with `inspected`. */
	| { type: 'inspect'; id: string }
	| { type: 'beginEdit'; id: string }
	| { type: 'endEdit'; id: string; revertTo?: string }
	| { type: 'restoreScroll'; x: number; y: number }
	/** Re-fetch the stylesheets loaded from these project-relative paths. */
	| { type: 'reloadStyles'; files: string[] }
	/** Show a style change before it's written (`null` takes it back). */
	| { type: 'liveStyle'; selector: string; prop: string; value: string | null }
	/** Drop every live style (the file now has them, or the edit was cancelled). */
	| { type: 'clearLive' }
	/**
	 * Animate mode (timeline-mode URL, so the page's own motion code is left out):
	 * build paused animations for these tracks, seeked to `at` ms; answered with `motionLoaded`.
	 */
	| { type: 'motionLoad'; tracks: MotionPlayTrack[]; reduced: boolean; at: number; reveal?: boolean }
	/** Outline this track's elements (answered with `motionRects` as the page scrolls), or stop. */
	| { type: 'motionFocus'; id: string | null }
	/** Move every animation to this time (ms on the scene clock). */
	| { type: 'motionSeek'; ms: number }
	/** Cancel the animations: the page shows its resting state. */
	| { type: 'motionClear' }
	/**
	 * Hold :hover, :active or :focus on the elements (the page's own rules for it
	 * apply), and/or add a state class; null selector releases it (AN-9).
	 */
	| { type: 'forceState'; selector: string | null; state: ForcedState | null; cls: string | null }
	/** Decks: scroll slide `index` (0-based) to the top. */
	| { type: 'goSlide'; index: number };

/** A deck slide (`<section class="slide">`): its element id and title (first heading). */
export interface SlideInfo {
	id: string | null;
	title: string;
}

export type ForcedState = 'hover' | 'active' | 'focus';

/** One timeline track as the bridge plays it (a PlanTrack from kiln-motion). */
export interface MotionPlayTrack {
	id: string;
	selector: string;
	children: string | null;
	order: 'first' | 'last' | 'center' | 'random';
	stepMs: number;
	delayMs: number;
	durationMs: number;
	/** null: infinite. */
	iterations: number | null;
	direction: string;
	fill: string;
	easing: string;
	easingFallback: string | null;
	keyframes: { offset: number; props: Partial<Record<string, string>> }[];
	reduced: { offset: number; props: Partial<Record<string, string>> }[] | null;
}

/** Bridge → parent */
export type FromBridge =
	| { type: 'ready'; path: string; title: string; scroll: { x: number; y: number } }
	| { type: 'hover'; id: string | null; rect: Rect | null; runtime: RuntimeInfo | null }
	| {
			type: 'click';
			id: string | null;
			rect: Rect | null;
			shift: boolean;
			runtime: RuntimeInfo | null;
			/** Comment mode: text the user selected in the element (cut at 500 characters). */
			quote?: string | null;
	  }
	| {
			type: 'inspected';
			id: string;
			rect: Rect;
			styles: Partial<Record<InspectProp, string>>;
			/** Visible text, trimmed and cut at 300 characters. */
			text: string;
			childCount: number;
	  }
	| { type: 'key'; key: string; shift: boolean; meta: boolean; alt: boolean }
	| { type: 'dblclick'; id: string }
	| { type: 'rects'; rects: Record<string, Rect> }
	| { type: 'scroll'; x: number; y: number }
	| { type: 'textCommitted'; id: string; text: string }
	| { type: 'editCancelled'; id: string }
	| { type: 'pageError'; message: string }
	/** Answer to reloadStyles: how many <link>s were swapped (0 = reload the page). */
	| { type: 'stylesReloaded'; matched: number; ms: number }
	/** Answer to motionLoad: how many elements each track animates. */
	| { type: 'motionLoaded'; counts: Record<string, number> }
	/** Where the focused track's elements are. */
	| { type: 'motionRects'; id: string; rects: Rect[] }
	/** After a click in Animate mode: tracks animating that element, nearest first. */
	| { type: 'motionPicked'; tracks: string[] }
	/** The page's slides and the one in view (-1: none), sent when either changes. */
	| { type: 'slides'; slides: SlideInfo[]; current: number };

const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const str = (v: unknown, max = 256): v is string => typeof v === 'string' && v.length <= max;
/** Source ids (`e12`) and runtime ids (`r3`). */
export const isElementId = (v: unknown): v is string => str(v, 32) && /^[er]\d+$/.test(v);
const idOrNull = (v: unknown) => v === null || isElementId(v);
const strArray = (v: unknown, n: number, max: number) => Array.isArray(v) && v.length <= n && v.every((x) => str(x, max));
const runtimeOrNull = (v: unknown): boolean => {
	if (v === null) return true;
	if (!v || typeof v !== 'object') return false;
	const r = v as Record<string, unknown>;
	return (
		str(r.tag, 64) &&
		/^[a-z][a-z0-9-]*$/.test(r.tag) &&
		strArray(r.classes, 32, 128) &&
		str(r.selector, 1024) &&
		str(r.html, 4100) &&
		(r.anchorId === null || (str(r.anchorId, 32) && /^e\d+$/.test(r.anchorId)))
	);
};
const rectOrNull = (v: unknown): boolean => {
	if (v === null) return true;
	if (typeof v !== 'object') return false;
	const r = v as Record<string, unknown>;
	return num(r.x) && num(r.y) && num(r.w) && num(r.h);
};

/** Validate a message from the bridge; returns null for anything malformed. */
export function parseFromBridge(data: unknown): FromBridge | null {
	if (!data || typeof data !== 'object') return null;
	const m = data as Record<string, unknown>;
	switch (m.type) {
		case 'ready': {
			const s = m.scroll as Record<string, unknown> | undefined;
			return str(m.path, 2048) && str(m.title, 1024) && s && num(s.x) && num(s.y)
				? (m as FromBridge)
				: null;
		}
		case 'hover':
			return idOrNull(m.id) && rectOrNull(m.rect) && runtimeOrNull(m.runtime) ? (m as FromBridge) : null;
		case 'click':
			return idOrNull(m.id) && rectOrNull(m.rect) && typeof m.shift === 'boolean' && runtimeOrNull(m.runtime) && (m.quote == null || str(m.quote, 500))
				? (m as FromBridge)
				: null;
		case 'inspected': {
			if (!isElementId(m.id) || !rectOrNull(m.rect) || m.rect === null || !str(m.text, 400)) return null;
			if (!num(m.childCount) || m.childCount < 0) return null;
			if (!m.styles || typeof m.styles !== 'object') return null;
			const known = new Set<string>(INSPECT_PROPS);
			const ok = Object.entries(m.styles as Record<string, unknown>).every(([k, v]) => known.has(k) && str(v, 1024));
			return ok ? (m as FromBridge) : null;
		}
		case 'key':
			return (FORWARDED_KEYS as readonly unknown[]).includes(m.key) && typeof m.shift === 'boolean' && typeof m.meta === 'boolean' && typeof m.alt === 'boolean'
				? (m as FromBridge)
				: null;
		case 'dblclick':
		case 'editCancelled':
			return idOrNull(m.id) && m.id !== null ? (m as FromBridge) : null;
		case 'rects': {
			if (!m.rects || typeof m.rects !== 'object') return null;
			const entries = Object.entries(m.rects as Record<string, unknown>);
			return entries.length <= 500 && entries.every(([k, v]) => idOrNull(k) && v !== null && rectOrNull(v))
				? (m as FromBridge)
				: null;
		}
		case 'scroll':
			return num(m.x) && num(m.y) ? (m as FromBridge) : null;
		case 'textCommitted':
			return idOrNull(m.id) && m.id !== null && str(m.text, 20_000) ? (m as FromBridge) : null;
		case 'pageError':
			return str(m.message, 4096) ? (m as FromBridge) : null;
		case 'stylesReloaded':
			return num(m.matched) && m.matched >= 0 && num(m.ms) ? (m as FromBridge) : null;
		case 'motionRects':
			return str(m.id, 64) && Array.isArray(m.rects) && m.rects.length <= 100 && m.rects.every((r) => r !== null && rectOrNull(r)) ? (m as FromBridge) : null;
		case 'slides':
			return Array.isArray(m.slides) &&
				m.slides.length <= 300 &&
				m.slides.every((x) => x && typeof x === 'object' && idOrNull((x as Record<string, unknown>).id) && str((x as Record<string, unknown>).title, 200)) &&
				num(m.current) &&
				m.current >= -1 &&
				m.current < 300
				? (m as FromBridge)
				: null;
		case 'motionPicked':
			return strArray(m.tracks, 20, 64) ? (m as FromBridge) : null;
		case 'motionLoaded': {
			if (!m.counts || typeof m.counts !== 'object') return null;
			const entries = Object.entries(m.counts as Record<string, unknown>);
			return entries.length <= 200 && entries.every(([k, v]) => k.length <= 64 && num(v) && v >= 0) ? (m as FromBridge) : null;
		}
		default:
			return null;
	}
}
