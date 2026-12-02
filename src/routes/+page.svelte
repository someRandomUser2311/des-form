<script lang="ts">
	import {
		ArrowUp,
		BookOpen,
		ChartColumn,
		MousePointerClick,
		PanelsTopLeft,
		Paperclip,
		Presentation,
		Smartphone
	} from '@lucide/svelte';
	import type { Component } from 'svelte';

	const types: [string, Component][] = [
		['Prototype', MousePointerClick],
		['Landing page', PanelsTopLeft],
		['Dashboard', ChartColumn],
		['Slide deck', Presentation],
		['Mobile app', Smartphone]
	];

	let brief = $state('');
	let kind = $state('Prototype');
</script>

<main class="main">
	<div class="titlebar" data-tauri-drag-region>
		<span class="spacer"></span>
		<a class="btn ghost sm" href="/library"><span class="icon-sm"><BookOpen /></span>Browse templates</a>
	</div>
	<div class="page">
		<div class="home">
			<div class="hello">
				<h1>What are we designing today?</h1>
				<p>
					Describe it in a sentence or two. Kiln drafts it in your design system, then you refine it
					with chat, edits and comments.
				</p>
			</div>

			<div class="composer">
				<textarea
					bind:value={brief}
					placeholder="e.g. A pricing page for a bike-repair subscription. Three tiers, FAQ, warm and friendly."
				></textarea>
				<div class="types">
					{#each types as [label, Icon] (label)}
						<button class="chip" class:on={kind === label} onclick={() => (kind = label)}>
							<span class="icon-sm"><Icon /></span>{label}
						</button>
					{/each}
				</div>
				<div class="bar">
					<button class="btn ghost icon sm" data-tip="Attach images or files" aria-label="Attach" disabled
						><Paperclip /></button
					>
					<span class="xs subtle">Connect a model provider in Settings to start designing.</span>
					<span class="spacer"></span>
					<button class="btn primary go" disabled data-tip="Available once a provider is connected">
						Create<ArrowUp />
					</button>
				</div>
			</div>
		</div>
	</div>
</main>

<style>
	.home {
		max-width: 760px;
		margin: 0 auto;
		padding: 56px 32px 64px;
	}
	.hello {
		text-align: center;
		margin-bottom: 26px;
	}
	.hello h1 {
		font: 400 44px/1.1 var(--font-display);
		letter-spacing: -0.01em;
	}
	.hello p {
		margin-top: 8px;
		color: var(--text-2);
		font-size: 14px;
	}
	.composer {
		background: var(--surface);
		border: 1px solid var(--border-strong);
		border-radius: 18px;
		box-shadow: var(--shadow-md);
		position: relative;
	}
	.composer:focus-within {
		border-color: var(--accent);
		box-shadow:
			0 0 0 4px var(--accent-soft),
			var(--shadow-md);
	}
	.composer textarea {
		display: block;
		width: 100%;
		min-height: 96px;
		max-height: 260px;
		padding: 16px 18px 6px;
		border: 0;
		outline: none;
		resize: none;
		background: transparent;
		font-size: 15px;
		line-height: 1.55;
	}
	.types {
		display: flex;
		gap: 6px;
		padding: 4px 14px 10px;
		flex-wrap: wrap;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 10px 10px 12px;
		border-top: 1px solid var(--border);
	}
	.go {
		height: 34px;
		padding: 0 14px;
		border-radius: 10px;
	}
</style>
