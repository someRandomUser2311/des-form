<script lang="ts">
	/**
	 * A page as it was at a revision, served from the revision store
	 * (`/p/<id>/~r/<revision>/<file>`), with changed elements outlined. The
	 * page runs as in the browser (interact mode), so its own animations play.
	 */
	import { BRIDGE_VERSION, parseFromBridge, type Rect } from '#lib/bridge/protocol.ts';
	import type { ElementMark } from '#lib/ipc/history.ts';

	interface Props {
		origin: string;
		projectId: string;
		revisionId: string;
		file: string;
		marks?: ElementMark[];
		/** Bump to load the page again (replays its animations). */
		reloadKey?: number;
		title: string;
		/** The page scrolled (to keep another frame in step). */
		onScroll?: (x: number, y: number) => void;
	}
	let { origin, projectId, revisionId, file, marks = [], reloadKey = 0, title, onScroll }: Props = $props();

	let iframe: HTMLIFrameElement | undefined = $state();
	let port: MessagePort | null = null;
	let rects = $state<Record<string, Rect>>({});
	let ready = $state(false);

	const src = $derived(`${origin}/p/${projectId}/~r/${revisionId}/${encodeURI(file)}?k=${reloadKey}`);

	function connect() {
		port?.close();
		port = null;
		rects = {};
		ready = false;
		const win = iframe?.contentWindow;
		if (!win) return;
		const channel = new MessageChannel();
		port = channel.port1;
		port.onmessage = (e) => {
			const msg = parseFromBridge(e.data);
			if (!msg) return;
			if (msg.type === 'ready') {
				ready = true;
				port?.postMessage({ type: 'setMode', mode: 'interact' });
				sendMarks();
			} else if (msg.type === 'rects') {
				rects = msg.rects;
			} else if (msg.type === 'scroll') {
				onScroll?.(msg.x, msg.y);
			}
		};
		win.postMessage({ kiln: 'connect', version: BRIDGE_VERSION }, '*', [channel.port2]);
	}

	function sendMarks() {
		port?.postMessage({ type: 'track', ids: marks.map((m) => m.id) });
	}

	$effect(() => {
		void marks;
		if (ready) sendMarks();
	});

	/** Scroll the page to match another frame. */
	export function scrollTo(x: number, y: number) {
		port?.postMessage({ type: 'restoreScroll', x, y });
	}

	$effect(() => () => port?.close());
</script>

<div class="rframe">
	<iframe bind:this={iframe} {title} sandbox="allow-scripts" {src} onload={connect}></iframe>
	<div class="marks" aria-hidden="true">
		{#each marks as m (m.id)}
			{@const r = rects[m.id]}
			{#if r && r.w > 0 && r.h > 0}
				<div class="mark {m.kind}" data-mark={m.kind} style:left="{r.x}px" style:top="{r.y}px" style:width="{r.w}px" style:height="{r.h}px">
					<span>{m.kind === 'changed' ? 'Changed' : m.kind === 'added' ? 'Added' : 'Removed'}</span>
				</div>
			{/if}
		{/each}
	</div>
</div>

<style>
	.rframe {
		position: relative;
		width: 100%;
		height: 100%;
		overflow: hidden;
		background: #fff;
	}
	iframe {
		display: block;
		width: 100%;
		height: 100%;
		border: 0;
		background: #fff;
	}
	.marks {
		position: absolute;
		inset: 0;
		pointer-events: none;
		overflow: hidden;
	}
	.mark {
		position: absolute;
		outline: 2px dashed var(--accent);
		outline-offset: 3px;
		border-radius: 3px;
	}
	.mark.removed {
		outline-color: var(--danger);
	}
	.mark.added {
		outline-color: var(--success);
	}
	.mark span {
		position: absolute;
		top: -19px;
		right: -4px;
		font: 600 9.5px var(--font);
		color: #fff;
		background: var(--accent);
		padding: 1px 5px;
		border-radius: 3px;
		white-space: nowrap;
	}
	.mark.removed span {
		background: var(--danger);
	}
	.mark.added span {
		background: var(--success);
	}
</style>
