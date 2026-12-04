<!--
	The running tour: dims the app, rings the current step's target and shows
	a card next to it. ← → or Enter move, Esc leaves.
-->
<script lang="ts">
	import { page } from '$app/state';
	import { ArrowLeft, ArrowRight, X } from '@lucide/svelte';
	import { tick } from 'svelte';
	import { place, type Rect, type Side } from '#lib/ui/placement.ts';
	import { help } from './tour.svelte.ts';
	import { onRoute, type TourStep } from './tours.ts';

	const PAD = 6;
	const CARD_W = 320;

	let card: HTMLDivElement | undefined = $state();
	let nextBtn: HTMLButtonElement | undefined = $state();
	let ring = $state<Rect | null>(null);
	let pos = $state({ top: 0, left: 0 });
	let side = $state<Side | null>(null);
	/** Steps whose target is on screen when the tour starts. */
	let steps = $state<TourStep[]>([]);
	let frame = 0;

	const tour = $derived(help.active);
	const step = $derived(steps[help.index] ?? null);
	const last = $derived(help.index >= steps.length - 1);

	const find = (s: TourStep) => (s.target ? document.querySelector<HTMLElement>(`[data-tour="${s.target}"]`) : null);
	const visible = (el: HTMLElement | null) => !!el && el.getClientRects().length > 0;

	// A new tour: keep the steps that have something to point at.
	$effect(() => {
		if (!tour) {
			steps = [];
			return;
		}
		const t = tour;
		// Let the screen finish rendering (chat, preview) before deciding.
		const id = setTimeout(() => {
			if (help.active !== t) return;
			steps = t.steps.filter((s) => !s.target || visible(find(s)));
			if (!steps.length) help.end();
		}, 60);
		return () => clearTimeout(id);
	});

	// Leaving the tour's screen ends it without marking it seen.
	$effect(() => {
		if (tour && !onRoute(tour, page.url.pathname)) help.abandon();
	});

	// Each step: bring the target into view, then follow it.
	$effect(() => {
		const s = step;
		cancelAnimationFrame(frame);
		if (!s) return;
		find(s)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
		void tick().then(() => nextBtn?.focus({ preventScroll: true }));
		const follow = () => {
			measure(s);
			frame = requestAnimationFrame(follow);
		};
		follow();
		return () => cancelAnimationFrame(frame);
	});

	function measure(s: TourStep) {
		const vw = window.innerWidth;
		const vh = window.innerHeight;
		const ch = card?.offsetHeight ?? 160;
		const el = find(s);
		if (!el || !visible(el)) {
			ring = null;
			side = null;
			pos = { top: Math.max(16, (vh - ch) / 2), left: Math.max(16, (vw - CARD_W) / 2) };
			return;
		}
		const r = el.getBoundingClientRect();
		const top = Math.max(4, r.top - PAD);
		const left = Math.max(4, r.left - PAD);
		const next: Rect = {
			top,
			left,
			width: Math.min(vw - 4, r.right + PAD) - left,
			height: Math.min(vh - 4, r.bottom + PAD) - top
		};
		if (!ring || ring.top !== next.top || ring.left !== next.left || ring.width !== next.width || ring.height !== next.height) ring = next;
		const p = place(next, CARD_W, ch, vw, vh, s.side ?? 'bottom', 12, 12);
		if (p.top !== pos.top || p.left !== pos.left) pos = { top: p.top, left: p.left };
		side = p.side;
	}

	function next() {
		if (last) help.end();
		else help.index += 1;
	}
	function back() {
		if (help.index > 0) help.index -= 1;
	}

	function onKey(e: KeyboardEvent) {
		if (!tour || !step) return;
		if (e.key === 'Escape') help.end();
		else if (e.key === 'ArrowRight') next();
		else if (e.key === 'ArrowLeft') back();
		else if (e.key === 'Tab') {
			// Keep focus inside the card.
			const items = [...(card?.querySelectorAll<HTMLElement>('button') ?? [])];
			const i = items.indexOf(document.activeElement as HTMLElement);
			const j = e.shiftKey ? (i <= 0 ? items.length - 1 : i - 1) : (i + 1) % items.length;
			items[j]?.focus();
		} else return;
		e.preventDefault();
		e.stopPropagation();
	}
</script>

<svelte:window onkeydowncapture={onKey} />

{#if tour && step}
	<div class="tour-veil" class:clear={!!ring} aria-hidden="true"></div>
	{#if ring}
		<div class="tour-ring" aria-hidden="true" style:top="{ring.top}px" style:left="{ring.left}px" style:width="{ring.width}px" style:height="{ring.height}px"></div>
	{/if}
	<div
		bind:this={card}
		class="tour-card"
		class:centered={!ring}
		data-side={side}
		role="dialog"
		aria-modal="true"
		aria-label="{tour.title}: {step.title}"
		style:top="{pos.top}px"
		style:left="{pos.left}px"
		style:width="{CARD_W}px"
	>
		<div class="tour-top">
			<span class="xs subtle">{tour.title} · {help.index + 1} of {steps.length}</span>
			<span class="spacer"></span>
			<button class="btn ghost icon sm" aria-label="Close tour" onclick={() => help.end()}><X /></button>
		</div>
		<h3>{step.title}</h3>
		<p class="small muted">{step.body}</p>
		<div class="tour-foot">
			<div class="tour-dots" aria-hidden="true">
				{#each { length: steps.length }, i (i)}<span class:on={i === help.index} class:done={i < help.index}></span>{/each}
			</div>
			<span class="spacer"></span>
			{#if help.index === 0}
				<button class="btn ghost sm" onclick={() => help.end()}>Skip tour</button>
			{:else}
				<button class="btn ghost sm" onclick={back}><ArrowLeft size={14} />Back</button>
			{/if}
			<button bind:this={nextBtn} class="btn primary sm" onclick={next}>
				{#if last}Done{:else}Next<ArrowRight size={14} />{/if}
			</button>
		</div>
	</div>
{/if}
