<script lang="ts">
	import { MessageSquareText, MousePointerClick, MessageCircleMore } from '@lucide/svelte';
</script>

<main class="main ob">
	<div class="titlebar has-traffic" data-tauri-drag-region></div>
	<div class="ob-body">
		<h1 class="ob-title">Design with your own models.</h1>
		<p class="ob-sub">
			Write a brief, pick a design system, and Kiln's agent builds a real HTML design. Then refine it
			down to a single element.
		</p>
		<div class="features">
			<div class="feature">
				<div class="ficon"><MessageSquareText /></div>
				<div><h4>Brief → design</h4><p class="muted small">Prototypes, landing pages, dashboards and slide decks as plain HTML, CSS and JS files you own.</p></div>
			</div>
			<div class="feature">
				<div class="ficon"><MousePointerClick /></div>
				<div><h4>Edit any element directly</h4><p class="muted small">Click to select, change text and styles in place. Only that element's source changes.</p></div>
			</div>
			<div class="feature">
				<div class="ficon" style="color:var(--comment)"><MessageCircleMore /></div>
				<div><h4>Comment on elements, send to the agent</h4><p class="muted small">Pin notes to exact elements and send one, some, or all to the agent with full context.</p></div>
			</div>
		</div>
		<div class="row" style="margin-top:24px">
			<a class="btn primary lg" href="/settings#providers">Connect a model provider</a>
			<a class="btn ghost lg" href="/">Skip for now</a>
		</div>
	</div>
</main>

<style>
	.ob-body {
		max-width: 560px;
		margin: 0 auto;
		padding: 48px 32px;
	}
	.ob-title {
		font: 400 44px/1.1 var(--font-display);
	}
	.ob-sub {
		margin-top: 10px;
		color: var(--text-2);
		font-size: 15px;
	}
	.features {
		display: flex;
		flex-direction: column;
		gap: 16px;
		margin-top: 28px;
	}
	.feature {
		display: flex;
		gap: 12px;
	}
	.feature p {
		margin-top: 2px;
	}
	.ficon {
		width: 34px;
		height: 34px;
		border-radius: 10px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
		flex: none;
	}
</style>
