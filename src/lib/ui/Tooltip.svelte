<!--
	One tooltip for the whole app. Any element with `data-tip="What it does"`
	gets one on hover (after a short delay) or keyboard focus. Text after two
	or more spaces is shown as a shortcut ("Undo  ⌘Z"). `data-tip-side`
	picks a side (default below; it flips when there is no room).
-->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { help } from '#lib/tour/tour.svelte.ts';
	import { place, splitTip, type Side } from './placement.ts';

	const DELAY = 450;
	/** Moving between controls soon after a tip shows them at once. */
	const WARM = 600;

	let anchor = $state<HTMLElement | null>(null);
	let tip = $state('');
	let side = $state<Side>('bottom');
	let pos = $state({ top: -9999, left: -9999 });
	let el: HTMLDivElement | undefined = $state();

	let pending: HTMLElement | null = null;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let lastHidden = 0;
	/** Pressed or scrolled: no tip again until the pointer leaves it. */
	let muted: HTMLElement | null = null;
	let frame = 0;
	/** The last input was a key press, so focus moves come from the keyboard. */
	let keyboard = false;

	const parts = $derived(splitTip(tip));

	function target(node: EventTarget | Element | null): HTMLElement | null {
		const t = node instanceof Element ? node.closest<HTMLElement>('[data-tip]') : null;
		if (!t || !t.dataset.tip?.trim() || t.getAttribute('aria-expanded') === 'true') return null;
		return t;
	}

	function enabled() {
		return help.tips && !help.active;
	}

	function show(t: HTMLElement) {
		clearTimeout(timer);
		pending = null;
		anchor = t;
		tip = t.dataset.tip ?? '';
		if (!t.hasAttribute('aria-describedby')) {
			t.setAttribute('aria-describedby', 'kiln-tip');
			t.dataset.tipDescribed = '';
		}
		void tick().then(position);
		loop();
	}

	function hide() {
		clearTimeout(timer);
		pending = null;
		if (anchor) {
			lastHidden = Date.now();
			if (anchor.dataset.tipDescribed !== undefined) {
				anchor.removeAttribute('aria-describedby');
				delete anchor.dataset.tipDescribed;
			}
		}
		anchor = null;
		cancelAnimationFrame(frame);
	}

	function hoverOn(t: HTMLElement | null) {
		if (t !== muted) muted = null;
		if (!t || !enabled() || t === muted) {
			if (!t) hide();
			else if (t !== anchor) hide();
			return;
		}
		if (t === anchor || t === pending) return;
		const warm = anchor !== null || Date.now() - lastHidden < WARM;
		if (anchor) hide();
		pending = t;
		clearTimeout(timer);
		timer = setTimeout(() => pending === t && t.isConnected && show(t), warm ? 60 : DELAY);
	}

	function position() {
		if (!anchor || !el) return;
		const r = anchor.getBoundingClientRect();
		const pref = (anchor.dataset.tipSide as Side | undefined) ?? 'bottom';
		const p = place(r, el.offsetWidth, el.offsetHeight, window.innerWidth, window.innerHeight, pref, 6);
		pos = { top: p.top, left: p.left };
		side = p.side;
	}

	/** Follow the anchor while shown; drop the tip if it goes away. */
	function loop() {
		cancelAnimationFrame(frame);
		frame = requestAnimationFrame(() => {
			if (!anchor) return;
			if (!anchor.isConnected || !enabled() || target(anchor) !== anchor) return hide();
			if (anchor.dataset.tip !== tip) tip = anchor.dataset.tip ?? '';
			position();
			loop();
		});
	}

	onMount(() => {
		help.load();
		let raf = 0;
		let last: PointerEvent | null = null;
		const onMove = (e: PointerEvent) => {
			if (e.pointerType === 'touch') return;
			last = e;
			if (raf) return;
			raf = requestAnimationFrame(() => {
				raf = 0;
				if (!last) return;
				// elementFromPoint also finds disabled buttons, which get no pointer events.
				hoverOn(target(document.elementFromPoint(last.clientX, last.clientY)));
			});
		};
		const onOut = (e: PointerEvent) => {
			// Left the window or went into the preview iframe.
			if (!e.relatedTarget || e.relatedTarget instanceof HTMLIFrameElement) hoverOn(null);
		};
		const quiet = () => {
			muted = anchor ?? pending;
			hide();
		};
		const onDown = () => {
			keyboard = false;
			quiet();
		};
		const onFocus = (e: FocusEvent) => {
			const t = target(e.target);
			if (t && enabled() && keyboard) show(t);
		};
		const onBlur = () => anchor && !anchor.matches(':hover') && hide();
		const onKey = (e: KeyboardEvent) => {
			keyboard = true;
			if (e.key === 'Escape' && anchor) hide();
		};
		document.addEventListener('pointermove', onMove, { passive: true });
		document.addEventListener('pointerout', onOut);
		document.addEventListener('pointerdown', onDown, true);
		document.addEventListener('wheel', quiet, { passive: true, capture: true });
		document.addEventListener('focusin', onFocus);
		document.addEventListener('focusout', onBlur);
		document.addEventListener('keydown', onKey, true);
		window.addEventListener('blur', hide);
		return () => {
			hide();
			cancelAnimationFrame(raf);
			document.removeEventListener('pointermove', onMove);
			document.removeEventListener('pointerout', onOut);
			document.removeEventListener('pointerdown', onDown, true);
			document.removeEventListener('wheel', quiet, true);
			document.removeEventListener('focusin', onFocus);
			document.removeEventListener('focusout', onBlur);
			document.removeEventListener('keydown', onKey, true);
			window.removeEventListener('blur', hide);
		};
	});
</script>

{#if anchor}
	<div bind:this={el} id="kiln-tip" class="tooltip" role="tooltip" data-side={side} style:top="{pos.top}px" style:left="{pos.left}px">
		<span>{parts.text}</span>{#if parts.kbd}<span class="tip-kbd">{parts.kbd}</span>{/if}
	</div>
{/if}
