<script lang="ts">
	import {
		BRIDGE_VERSION,
		parseFromBridge,
		type FromBridge,
		type PreviewMode,
		type Rect,
		type ToBridge
	} from '#lib/bridge/protocol.ts';
	import type { ElementInfo, FileMap, PreviewApi } from '#lib/ipc/preview.ts';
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
		/** The selected elements changed. */
		onSelection?: (els: SelectedElement[]) => void;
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
		onSelection
	}: Props = $props();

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
	let map = $state<FileMap | null>(null);
	let hover = $state<{ id: string; rect: Rect } | null>(null);
	let selected = $state<string[]>([]);
	let rects = $state<Record<string, Rect>>({});
	/** Element the user asked to edit; only its textCommitted is accepted. */
	let editingId: string | null = null;
	let busy = $state(false);
	const scrollByFile: Record<string, { x: number; y: number }> = {};

	const src = $derived(`${origin}/p/${projectId}/${encodeURI(srcFile)}?r=${reloadToken}.${localReload}`);
	const byId = $derived(new Map((map?.elements ?? []).map((e) => [e.id, e])));

	function post(msg: ToBridge) {
		port?.postMessage(msg);
	}

	$effect(() => {
		post({ type: 'setMode', mode });
		if (mode === 'interact') hover = null;
	});

	function connect() {
		port?.close();
		port = null;
		map = null;
		hover = null;
		selected = [];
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
			map = await api.elementMap(projectId, f);
			onEvent?.(`Bridge connected · ${f} · ${map.elements.length} elements`);
		} catch (e) {
			map = null;
			onEvent?.(`No element map for ${f}: ${(e as Error).message}`, 'warn');
		}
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
				await loadMap(f);
				break;
			}
			case 'hover':
				hover = msg.id && msg.rect && byId.has(msg.id) ? { id: msg.id, rect: msg.rect } : null;
				break;
			case 'click':
				if (!msg.id || !byId.has(msg.id)) {
					selected = [];
				} else if (msg.shift) {
					selected = selected.includes(msg.id) ? selected.filter((s) => s !== msg.id) : [...selected, msg.id];
				} else {
					selected = [msg.id];
				}
				if (msg.id && msg.rect) rects = { ...rects, [msg.id]: msg.rect };
				post({ type: 'select', ids: $state.snapshot(selected) });
				break;
			case 'dblclick': {
				const el = byId.get(msg.id);
				if (!el) return;
				if (!el.textEditable) {
					onEvent?.(`<${el.tag}> contains markup or comments, so its text can't be edited inline`, 'warn');
					return;
				}
				editingId = msg.id;
				selected = [msg.id];
				post({ type: 'select', ids: [msg.id] });
				post({ type: 'beginEdit', id: msg.id });
				break;
			}
			case 'rects':
				rects = msg.rects;
				if (hover && msg.rects[hover.id]) hover = { id: hover.id, rect: msg.rects[hover.id] };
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
			case 'stylesReloaded': {
				const waiters = styleWaiters;
				styleWaiters = [];
				for (const w of waiters) w(msg.matched, msg.ms);
				break;
			}
		}
	}

	async function commitText(id: string, text: string) {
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
			map = { ...map, hash: out.hash };
			if (out.changed) onEdited?.(file);
		} catch (e) {
			onEvent?.(`Edit failed: ${(e as Error).message}. Reloading the page.`, 'error');
			// Setting src (even to the same URL) reloads the page with the unchanged source.
			iframe?.setAttribute('src', src);
		} finally {
			busy = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && selected.length) {
			selected = [];
			post({ type: 'select', ids: [] });
		}
	}

	/** Take one element out of the selection (from the composer's chip). */
	export function deselect(id: string) {
		selected = selected.filter((s) => s !== id);
		post({ type: 'select', ids: $state.snapshot(selected) });
	}

	$effect(() => {
		const els = selected
			.map((id) => byId.get(id))
			.filter((e): e is ElementInfo => !!e)
			.map((e) => ({ id: e.id, file, label: elementLabel(e, null, file) }));
		onSelection?.(els);
	});

	const hoverEl = $derived(hover ? byId.get(hover.id) : undefined);
	const selectedEls = $derived(
		selected.map((id) => ({ id, el: byId.get(id), rect: rects[id] })).filter((s): s is { id: string; el: ElementInfo; rect: Rect } => !!s.el && !!s.rect)
	);
</script>

<svelte:window onkeydown={onKey} />

<div class="canvas" class:busy class:fill={width === 'fill'} bind:this={host} style:--pad="{PAD}px">
	<div class="slot" style:width="{view.w * view.s}px" style:height="{view.h * view.s}px">
	<div class="frame" style:width="{view.w}px" style:height="{view.h}px" style:transform="scale({view.s})">
		<iframe bind:this={iframe} title="Design preview" sandbox="allow-scripts" {src} onload={connect}></iframe>
		<div class="overlay" aria-hidden="true">
			{#each selectedEls as s (s.id)}
				<div class="box sel" style:left="{s.rect.x}px" style:top="{s.rect.y}px" style:width="{s.rect.w}px" style:height="{s.rect.h}px">
					<span class="tag sel-tag">{elementLabel(s.el, s.rect, file)}</span>
				</div>
			{/each}
			{#if hover && hoverEl && !selected.includes(hover.id)}
				<div class="box hov" style:left="{hover.rect.x}px" style:top="{hover.rect.y}px" style:width="{hover.rect.w}px" style:height="{hover.rect.h}px">
					<span class="tag" class:below={hover.rect.y < 24}>{elementLabel(hoverEl, hover.rect, file)}</span>
				</div>
			{/if}
		</div>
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
	.overlay {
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
	.sel-tag {
		background: var(--text);
		color: var(--surface);
	}
	.busy iframe {
		opacity: 0.85;
	}
</style>
