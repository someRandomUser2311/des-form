<script lang="ts">
	import {
		BRIDGE_VERSION,
		parseFromBridge,
		type ForcedState,
		type SlideInfo,
		type FromBridge,
		type MotionPlayTrack,
		type PreviewMode,
		type Rect,
		type ToBridge
	} from '#lib/bridge/protocol.ts';
	import { untrack, type Snippet } from 'svelte';
	import type { SnapRect } from '#lib/ipc/comments.ts';
	import { PreviewError, type EditResult, type ElementEdit, type PreviewApi } from '#lib/ipc/preview.ts';
	import { Inspection, type Inspected } from '#lib/studio/inspect/inspection.svelte.ts';
	import { elementLabel, fileFromPath, type SelectedElement } from './label.ts';

	interface Props {
		api: PreviewApi;
		origin: string;
		projectId: string;
		/** Page to show first, relative to the project. */
		entry: string;
		mode: PreviewMode;
		/** Bump to reload the preview (scroll position is kept). */
		reloadToken?: number;
		/** Page width in CSS px, or 'fill' to use the space available. */
		width?: number | 'fill';
		/** Scale, or 'fit' to shrink a wide page to the space available. */
		zoom?: number | 'fit';
		onEvent?: (line: string, level?: 'info' | 'warn' | 'error') => void;
		/** Effective scale after 'fit' is resolved. */
		onScale?: (scale: number) => void;
		/** The page shown changed (navigation inside the preview). */
		onFile?: (file: string) => void;
		/** An inline edit was written to this file. */
		onEdited?: (file: string) => void;
		/** An in-place text edit was saved (it's recorded as a revision). */
		onTextEdited?: (file: string) => void;
		/** The selected elements changed. */
		onSelection?: (els: SelectedElement[]) => void;
		/** Shared selection; the canvas keeps its own when none is given. */
		inspection?: Inspection;
		/** A navigation key pressed while the preview had focus. */
		onKey?: (key: { key: string; shift: boolean; meta: boolean; alt: boolean }) => void;
		/** Numbered comment pins, on their elements. */
		pins?: { n: number; id: string; elementId: string; status: string }[];
		onPin?: (commentId: string) => void;
		/** Comment mode: elements clicked (with the text selected in them). */
		onComment?: (ids: string[], quote: string | null) => void;
		/** Drawn next to this element (a comment popover), in canvas pixels. */
		popAnchor?: string | null;
		popover?: Snippet<[{ left: number; top: number }]>;
		/**
		 * Animate mode: the page is served without its generated motion code and
		 * these tracks are played by the bridge, paused at `motionTime` (ms).
		 */
		motion?: { tracks: MotionPlayTrack[]; reduced: boolean; reveal?: boolean } | null;
		motionTime?: number;
		/** Track whose elements are outlined, with this label. */
		motionFocus?: { id: string; label: string } | null;
		/** How many elements each track animates (after every load). */
		onMotionLoaded?: (counts: Record<string, number>) => void;
		/** A click in the preview hit elements of these tracks (nearest first). */
		onMotionPicked?: (tracks: string[]) => void;
		/** Hold an interaction state (or a state class) on these elements. */
		forced?: { selector: string; state: ForcedState | null; cls: string | null } | null;
		/** Decks: the page's slides and the one in view. */
		onSlides?: (slides: SlideInfo[], current: number) => void;
	}


	let {
		api,
		origin,
		projectId,
		entry,
		mode,
		reloadToken = 0,
		width = 'fill',
		zoom = 'fit',
		onEvent,
		onScale,
		onFile,
		onEdited,
		onTextEdited,
		onSelection,
		inspection,
		onKey: onForwardedKey,
		pins = [],
		onPin,
		onComment,
		popAnchor = null,
		popover,
		motion = null,
		motionTime = 0,
		motionFocus = null,
		onMotionLoaded,
		onMotionPicked,
		forced = null,
		onSlides
	}: Props = $props();

	const own = new Inspection();
	const insp = $derived(inspection ?? own);

	let host: HTMLDivElement | undefined = $state();
	let avail = $state({ w: 0, h: 0 });
	const PAD = 16;

	$effect(() => {
		if (!host) return;
		const ro = new ResizeObserver(([e]) => {
			avail = { w: Math.max(0, e.contentRect.width), h: Math.max(0, e.contentRect.height) };
		});
		ro.observe(host);
		return () => ro.disconnect();
	});

	/** Size of the page in CSS px, and the scale it is drawn at. */
	const view = $derived.by(() => {
		const aw = Math.max(1, avail.w);
		const ah = Math.max(1, avail.h);
		let s: number;
		let w: number;
		if (width === 'fill') {
			s = zoom === 'fit' ? 1 : zoom;
			w = aw / s;
		} else {
			s = zoom === 'fit' ? Math.min(1, aw / width) : zoom;
			w = width;
		}
		return { s, w: Math.round(w), h: Math.round(ah / s) };
	});

	$effect(() => onScale?.(view.s));

	/** Waiters for the bridge's answer to reloadStyles. */
	let styleWaiters: ((matched: number, ms: number) => void)[] = [];

	/**
	 * Re-fetch changed stylesheets without reloading the page. Falls back to a
	 * full reload when the page doesn't link them directly (or no bridge yet).
	 */
	export function reloadStyles(files: string[]): Promise<{ swapped: boolean; ms: number }> {
		if (!port) {
			reloadNow();
			return Promise.resolve({ swapped: false, ms: 0 });
		}
		return new Promise((resolve) => {
			const timer = setTimeout(() => {
				styleWaiters = styleWaiters.filter((w) => w !== waiter);
				reloadNow();
				resolve({ swapped: false, ms: 0 });
			}, 1500);
			const waiter = (matched: number, ms: number) => {
				clearTimeout(timer);
				if (matched === 0) reloadNow();
				resolve({ swapped: matched > 0, ms });
			};
			styleWaiters.push(waiter);
			post({ type: 'reloadStyles', files });
		});
	}

	let localReload = $state(0);
	/** Reload the page now, keeping its scroll position. */
	export function reloadNow() {
		srcFile = file;
		localReload++;
	}

	let iframe: HTMLIFrameElement | undefined = $state();
	let port: MessagePort | null = null;
	/** Page currently shown (follows navigation inside the preview). */
	let file = $derived(entry);
	/** Page the iframe's src points at; follows `file` only when we reload. */
	let srcFile = $derived(entry);
	let hover = $state<{ id: string; rect: Rect } | null>(null);
	let rects = $state<Record<string, Rect>>({});
	/** Element the user asked to edit; only its textCommitted is accepted. */
	let editingId: string | null = null;
	let busy = $state(false);
	const scrollByFile: Record<string, { x: number; y: number }> = {};

	const timeline = $derived(motion !== null);
	const src = $derived(`${origin}/p/${projectId}/${timeline ? '~t/' : ''}${encodeURI(srcFile)}?r=${reloadToken}.${localReload}`);

	/** Decks: bring slide `index` (0-based) to the top of the preview. */
	export function goSlide(index: number) {
		post({ type: 'goSlide', index });
	}

	function post(msg: ToBridge) {
		port?.postMessage(msg);
	}

	$effect(() => {
		post({ type: 'setMode', mode });
		if (mode === 'interact') hover = null;
	});

	// Keep the bridge in step with the shared selection, highlight and reveal requests.
	$effect(() => {
		const ids = $state.snapshot(insp.selected);
		post({ type: 'select', ids });
		if (ids.length === 1) post({ type: 'inspect', id: ids[0] });
		else insp.details = null;
	});
	$effect(() => post({ type: 'highlight', id: insp.highlight }));
	// Pins follow their elements as the page scrolls and reflows.
	const tracked = $derived([...new Set([...pins.map((p) => p.elementId), ...(popAnchor ? [popAnchor] : [])])]);
	$effect(() => post({ type: 'track', ids: tracked }));
	$effect(() => {
		if (insp.revealSeq && insp.selected[0]) post({ type: 'reveal', id: insp.selected[0] });
	});

	// Animate: (re)build the animations when the tracks change, seek as the playhead moves.
	function postMotion() {
		if (motion) post({ type: 'motionLoad', tracks: $state.snapshot(motion.tracks) as MotionPlayTrack[], reduced: motion.reduced, at: motionTime, reveal: motion.reveal });
		else post({ type: 'motionClear' });
	}
	let motionBoxes = $state<Rect[]>([]);
	$effect(() => {
		const id = motionFocus?.id ?? null;
		if (!id) motionBoxes = [];
		post({ type: 'motionFocus', id });
	});
	$effect(() => {
		void motion;
		untrack(postMotion);
	});
	$effect(() => post({ type: 'motionSeek', ms: motionTime }));
	const postForced = () => post({ type: 'forceState', selector: forced?.selector ?? null, state: forced?.state ?? null, cls: forced?.cls ?? null });
	$effect(() => {
		void forced;
		untrack(postForced);
	});

	/** Ask again for the selected element's computed styles (after a style change). */
	export function refreshInspect() {
		if (insp.selected.length === 1) post({ type: 'inspect', id: insp.selected[0] });
	}

	function connect() {
		port?.close();
		port = null;
		hover = null;
		rects = {};
		editingId = null;
		const win = iframe?.contentWindow;
		if (!win) return;
		const channel = new MessageChannel();
		port = channel.port1;
		port.onmessage = (e) => {
			const msg = parseFromBridge(e.data);
			if (msg) void handle(msg);
			else onEvent?.('Ignored a malformed message from the preview', 'warn');
		};
		// The sandboxed page has an opaque origin, so '*' is the only possible target.
		win.postMessage({ kiln: 'connect', version: BRIDGE_VERSION }, '*', [channel.port2]);
	}

	async function loadMap(f: string) {
		try {
			const m = await api.elementMap(projectId, f);
			insp.setMap(f, m);
			onEvent?.(`Bridge connected · ${f} · ${m.elements.length} elements`);
		} catch (e) {
			insp.setMap(f, null);
			onEvent?.(`No element map for ${f}: ${(e as Error).message}`, 'warn');
		}
		// Re-select what's still there after a reload.
		const ids = $state.snapshot(insp.selected);
		post({ type: 'select', ids });
		post({ type: 'track', ids: $state.snapshot(tracked) });
		if (ids.length === 1) post({ type: 'inspect', id: ids[0] });
	}

	async function handle(msg: FromBridge) {
		switch (msg.type) {
			case 'ready': {
				const f = fileFromPath(msg.path, projectId);
				if (!f) return;
				file = f;
				onFile?.(f);
				post({ type: 'setMode', mode });
				const saved = scrollByFile[f];
				if (saved) post({ type: 'restoreScroll', ...saved });
				postMotion();
				post({ type: 'motionFocus', id: motionFocus?.id ?? null });
				if (forced) postForced();
				await loadMap(f);
				break;
			}
			case 'hover':
				if (msg.id && msg.runtime) insp.addRuntime(msg.id, msg.runtime);
				hover = msg.id && msg.rect && insp.get(msg.id) ? { id: msg.id, rect: msg.rect } : null;
				break;
			case 'click':
				if (msg.id && msg.runtime) insp.addRuntime(msg.id, msg.runtime);
				if (msg.id && msg.rect) rects = { ...rects, [msg.id]: msg.rect };
				if (!msg.id || !insp.get(msg.id)) insp.clear();
				else if (msg.shift) insp.toggle(msg.id);
				else insp.select([msg.id]);
				if (mode === 'comment' && msg.id && insp.get(msg.id) && insp.selected.length) {
					onComment?.(msg.shift ? [...insp.selected] : [msg.id], msg.quote ?? null);
				}
				break;
			case 'dblclick': {
				const p = insp.get(msg.id);
				if (p?.kind !== 'source') return;
				if (!p.el.textEditable) {
					onEvent?.(`<${p.el.tag}> contains markup or comments, so its text can't be edited inline`, 'warn');
					return;
				}
				editingId = msg.id;
				insp.select([msg.id]);
				post({ type: 'beginEdit', id: msg.id });
				break;
			}
			case 'inspected': {
				const waiting = inspectWaiters.get(msg.id);
				if (waiting) {
					inspectWaiters.delete(msg.id);
					for (const w of waiting) w({ id: msg.id, rect: msg.rect, styles: msg.styles, text: msg.text, childCount: msg.childCount });
				}
				if (insp.selected.length === 1 && insp.selected[0] === msg.id) {
					insp.details = { id: msg.id, rect: msg.rect, styles: msg.styles, text: msg.text, childCount: msg.childCount };
				}
				break;
			}
			case 'key':
				if (onForwardedKey) onForwardedKey({ key: msg.key, shift: msg.shift, meta: msg.meta, alt: msg.alt });
				else if (msg.key === 'Escape') insp.clear();
				break;
			case 'rects':
				rects = msg.rects;
				if (hover && msg.rects[hover.id]) hover = { id: hover.id, rect: msg.rects[hover.id] };
				else if (insp.highlight && msg.rects[insp.highlight]) hover = { id: insp.highlight, rect: msg.rects[insp.highlight] };
				break;
			case 'scroll':
				scrollByFile[file] = { x: msg.x, y: msg.y };
				break;
			case 'editCancelled':
				if (msg.id === editingId) editingId = null;
				break;
			case 'textCommitted':
				await commitText(msg.id, msg.text);
				break;
			case 'pageError':
				onEvent?.(`Page error: ${msg.message}`, 'error');
				break;
			case 'motionLoaded':
				onMotionLoaded?.(msg.counts);
				break;
			case 'motionRects':
				motionBoxes = motionFocus && msg.id === motionFocus.id ? msg.rects : [];
				break;
			case 'motionPicked':
				onMotionPicked?.(msg.tracks);
				break;
			case 'slides':
				onSlides?.(msg.slides, msg.current);
				break;
			case 'stylesReloaded': {
				const waiters = styleWaiters;
				styleWaiters = [];
				for (const w of waiters) w(msg.matched, msg.ms);
				refreshInspect();
				break;
			}
		}
	}

	async function commitText(id: string, text: string) {
		const map = insp.map;
		if (id !== editingId || !map) {
			onEvent?.(`Ignored an edit the user didn't start (${id})`, 'warn');
			return;
		}
		editingId = null;
		busy = true;
		try {
			const out = await api.editText(projectId, file, id, text, map.hash);
			onEvent?.(
				out.changed
					? `Saved text of ${id} · replaced bytes ${out.replaced?.[0]}–${out.replaced?.[1]} of ${file}`
					: `No change to ${id}`
			);
			insp.map = { ...map, hash: out.hash };
			if (out.changed) {
				onEdited?.(file);
				onTextEdited?.(file);
			}
		} catch (e) {
			onEvent?.(`Edit failed: ${(e as Error).message}. Reloading the page.`, 'error');
			// Setting src (even to the same URL) reloads the page with the unchanged source.
			iframe?.setAttribute('src', src);
		} finally {
			busy = false;
		}
	}

	// Standalone (the debug page): Escape clears. The Studio handles its own keys.
	function onKey(e: KeyboardEvent) {
		if (!inspection && e.key === 'Escape' && insp.selected.length) insp.clear();
	}

	/** Show a style change before it's written; `null` takes it back. */
	export function liveStyle(selector: string, prop: string, value: string | null) {
		post({ type: 'liveStyle', selector, prop, value });
	}

	export function clearLive() {
		post({ type: 'clearLive' });
	}

	/** Start editing an element's text in place (as a double-click does). */
	export function editTextOf(id: string): boolean {
		const p = insp.get(id);
		if (p?.kind !== 'source' || !p.el.textEditable) return false;
		editingId = id;
		post({ type: 'beginEdit', id });
		return true;
	}

	/**
	 * Apply a manual edit to the page's source. The page reloads (or, when only
	 * stylesheets changed, swaps them), and the selection follows the element.
	 */
	export async function applyEdit(id: string, edit: ElementEdit): Promise<EditResult | null> {
		const map = insp.map;
		if (!map || busy) return null;
		busy = true;
		try {
			const out = await api.editElement(projectId, file, id, edit, map.hash);
			if (!out.changed) {
				clearLive();
				return out;
			}
			onEvent?.(`${out.label} · ${out.files.join(', ')}`);
			insp.map = { ...map, hash: out.hash };
			if (out.files.includes(file)) {
				// Ids after the edit point change; keep the one the backend names
				// (it's checked against the new element map once the page reloads).
				insp.selected = out.select ? [out.select] : [];
				reloadNow();
			} else {
				await reloadStyles(out.files);
				clearLive();
			}
			for (const f of out.files) onEdited?.(f);
			return out;
		} catch (e) {
			clearLive();
			const conflict = e instanceof PreviewError && e.kind === 'conflict';
			onEvent?.(
				conflict ? `${file} changed on disk; reloaded the page. Try the edit again.` : `Edit failed: ${(e as Error).message}`,
				'error'
			);
			if (conflict) reloadNow();
			return null;
		} finally {
			busy = false;
		}
	}

	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- bookkeeping, never rendered
	const inspectWaiters = new Map<string, ((d: Inspected | null) => void)[]>();

	/** An element's computed styles and box, now (null when it isn't on the page). */
	export function inspectNow(id: string): Promise<Inspected | null> {
		if (!port) return Promise.resolve(null);
		return new Promise((resolve) => {
			const timer = setTimeout(() => done(null), 1000);
			const done = (d: Inspected | null) => {
				clearTimeout(timer);
				resolve(d);
			};
			inspectWaiters.set(id, [...(inspectWaiters.get(id) ?? []), done]);
			post({ type: 'inspect', id });
		});
	}

	/**
	 * Where an element is drawn in the window (CSS px), cut to the visible part
	 * of the preview; null when none of it is visible.
	 */
	export function screenRect(id: string, r: Rect | null = rects[id] ?? null): SnapRect | null {
		if (!iframe || !r) return null;
		const box = iframe.getBoundingClientRect();
		const s = view.s;
		const x0 = Math.max(box.left, box.left + r.x * s);
		const y0 = Math.max(box.top, box.top + r.y * s);
		const x1 = Math.min(box.right, box.left + (r.x + r.w) * s);
		const y1 = Math.min(box.bottom, box.top + (r.y + r.h) * s);
		if (x1 - x0 < 2 || y1 - y0 < 2) return null;
		return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
	}

	/**
	 * Screen area around the focused track's elements (Animate), padded, or the
	 * whole preview: what a time-pinned comment's frames show.
	 */
	export function motionRect(): SnapRect | null {
		if (!iframe) return null;
		const box = iframe.getBoundingClientRect();
		const clip = (x0: number, y0: number, x1: number, y1: number): SnapRect | null => {
			const r = { x: Math.max(box.left, x0), y: Math.max(box.top, y0), w: 0, h: 0 };
			r.w = Math.min(box.right, x1) - r.x;
			r.h = Math.min(box.bottom, y1) - r.y;
			return r.w > 2 && r.h > 2 ? r : null;
		};
		if (motionBoxes.length) {
			const s = view.s;
			const pad = 32;
			const x0 = Math.min(...motionBoxes.map((r) => r.x)) * s + box.left - pad;
			const y0 = Math.min(...motionBoxes.map((r) => r.y)) * s + box.top - pad;
			const x1 = Math.max(...motionBoxes.map((r) => r.x + r.w)) * s + box.left + pad;
			const y1 = Math.max(...motionBoxes.map((r) => r.y + r.h)) * s + box.top + pad;
			const r = clip(x0, y0, x1, y1);
			if (r) return r;
		}
		return clip(box.left, box.top, box.right, box.bottom);
	}

	/** Take one element out of the selection (from the composer's chip). */
	export function deselect(id: string) {
		insp.select(insp.selected.filter((s) => s !== id));
	}

	$effect(() => {
		onSelection?.(insp.attachments());
	});

	/** `h1.title 320×48 · index.html:14`, or `div.toast 200×40 · runtime`. */
	function tagLabel(id: string, rect: Rect): string {
		const p = insp.get(id);
		if (!p) return id;
		if (p.kind === 'source') return elementLabel(p.el, rect, file);
		return `${insp.name(id)} ${Math.round(rect.w)}×${Math.round(rect.h)} · runtime`;
	}

	/** Pins on visible elements, in canvas pixels. */
	const pinSpots = $derived(
		pins.flatMap((p) => {
			const r = rects[p.elementId];
			if (!r || r.y + r.h < 0 || r.y > view.h || r.x > view.w) return [];
			return [{ ...p, left: Math.max(r.x, 0) * view.s, top: Math.max(r.y, 0) * view.s }];
		})
	);
	const popAt = $derived.by(() => {
		const r = popAnchor ? rects[popAnchor] : null;
		if (!r) return null;
		const s = view.s;
		const width = view.w * s;
		const left = Math.max(8, Math.min((r.x + r.w) * s + 12, width - 300));
		const top = Math.max(8, Math.min(r.y * s, view.h * s - 200));
		return { left, top };
	});

	const selectedEls = $derived(
		insp.selected.filter((id) => insp.get(id) && rects[id]).map((id) => ({ id, rect: rects[id], runtime: id.startsWith('r') }))
	);
</script>

<svelte:window onkeydown={onKey} />

<div class="canvas" class:busy class:fill={width === 'fill'} bind:this={host} style:--pad="{PAD}px">
	<div class="slot" style:width="{view.w * view.s}px" style:height="{view.h * view.s}px">
	<div class="frame" style:width="{view.w}px" style:height="{view.h}px" style:transform="scale({view.s})">
		<iframe bind:this={iframe} title="Design preview" sandbox="allow-scripts" {src} onload={connect}></iframe>
		<div class="overlay" aria-hidden="true">
			{#if motionFocus}
				{#each motionBoxes as r, i (i)}
					<div class="box motion" data-motion-box style:left="{r.x}px" style:top="{r.y}px" style:width="{r.w}px" style:height="{r.h}px">
						{#if i === 0}<span class="tag" class:below={r.y < 24}>{motionFocus.label}</span>{/if}
					</div>
				{/each}
			{/if}
			{#each selectedEls as s (s.id)}
				<div class="box sel" class:rt={s.runtime} data-sel={s.id} style:left="{s.rect.x}px" style:top="{s.rect.y}px" style:width="{s.rect.w}px" style:height="{s.rect.h}px">
					<span class="tag sel-tag" class:below={s.rect.y < 24}>{tagLabel(s.id, s.rect)}</span>
				</div>
			{/each}
			{#if hover && insp.get(hover.id) && !insp.selected.includes(hover.id)}
				<div class="box hov" class:rt={hover.id.startsWith('r')} style:left="{hover.rect.x}px" style:top="{hover.rect.y}px" style:width="{hover.rect.w}px" style:height="{hover.rect.h}px">
					<span class="tag" class:below={hover.rect.y < 24}>{tagLabel(hover.id, hover.rect)}</span>
				</div>
			{/if}
		</div>
	</div>
	<div class="pins">
		{#each pinSpots as p (p.id)}
			<button class="pin {p.status}" style:left="{p.left}px" style:top="{p.top}px" aria-label="Comment {p.n}" data-tip="Comment #{p.n}" onclick={() => onPin?.(p.id)}>{p.n}</button>
		{/each}
		{#if popAt && popover}
			{@render popover(popAt)}
		{/if}
	</div>
	</div>
</div>

<style>
	.canvas {
		flex: 1;
		min-height: 0;
		min-width: 0;
		display: flex;
		justify-content: center;
		background: var(--canvas);
		padding: var(--pad);
		overflow: auto;
		box-sizing: border-box;
	}
	.slot {
		position: relative;
		flex: none;
	}
	.frame {
		position: absolute;
		top: 0;
		left: 0;
		transform-origin: 0 0;
		border-radius: var(--r-md);
		overflow: hidden;
		background: #fff;
		box-shadow: var(--shadow-md);
		border: 1px solid var(--border);
	}
	iframe {
		width: 100%;
		height: 100%;
		border: 0;
		display: block;
		background: #fff;
	}
	/* Undo the global .overlay (a modal backdrop): hidden, dimmed, padded, fixed. */
	.overlay {
		display: block;
		background: none;
		padding: 0;
		z-index: auto;
		position: absolute;
		inset: 0;
		pointer-events: none;
		overflow: hidden;
	}
	.box {
		position: absolute;
		border-radius: 2px;
	}
	.hov {
		outline: 1.5px solid var(--accent);
		background: color-mix(in srgb, var(--accent) 6%, transparent);
	}
	.sel {
		outline: 2px solid var(--accent);
	}
	.tag {
		position: absolute;
		left: -1px;
		bottom: calc(100% + 4px);
		padding: 2px 6px;
		border-radius: 4px;
		background: var(--accent);
		color: #fff;
		font: 500 11px/16px var(--font-mono);
		white-space: nowrap;
	}
	.tag.below {
		bottom: auto;
		top: calc(100% + 4px);
	}
	.box.rt {
		outline-style: dashed;
	}
	.box.motion {
		outline: 2px solid var(--accent);
		background: color-mix(in srgb, var(--accent) 5%, transparent);
	}
	.sel-tag {
		background: var(--text);
		color: var(--surface);
	}
	.pins {
		position: absolute;
		inset: 0;
		pointer-events: none;
	}
	.pin {
		position: absolute;
		pointer-events: auto;
		width: 24px;
		height: 24px;
		margin: -12px 0 0 -12px;
		padding: 0;
		border: 0;
		border-radius: 50% 50% 50% 3px;
		background: var(--comment);
		color: #fff;
		display: grid;
		place-items: center;
		font: 700 11px var(--font);
		box-shadow:
			0 2px 6px rgba(0, 0, 0, 0.25),
			0 0 0 2px #fff;
		cursor: pointer;
		z-index: 6;
		transition: transform 0.1s;
	}
	.pin:hover {
		transform: scale(1.12);
	}
	.pin.sent {
		background: var(--accent);
	}
	.pin.sent::after {
		content: '';
		position: absolute;
		inset: -4px;
		border-radius: 50%;
		border: 2px solid var(--accent);
		opacity: 0.5;
		animation: pin-pulse 1.4s infinite;
	}
	.pin.review {
		background: var(--warning);
	}
	@keyframes pin-pulse {
		50% {
			transform: scale(1.25);
			opacity: 0;
		}
	}
	.busy iframe {
		opacity: 0.85;
	}
</style>
