<script lang="ts">
	import { FolderInput, LayoutTemplate, Sparkles } from '@lucide/svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
</script>

<PageFrame>
	<PageHead title="Projects">Every project is a folder of plain HTML, CSS and JS on your disk.</PageHead>
	<div class="card">
		<EmptyState icon={LayoutTemplate} title="No projects yet">
			Describe what you want to make — a landing page, a dashboard, a deck — and Kiln will draft it
			with your design system. You can then refine it with chat, direct edits and comments.
			{#snippet actions()}
				<a class="btn primary lg" href="/"><Sparkles />Start a new design</a>
				<button class="btn lg" disabled><FolderInput />Import folder</button>
			{/snippet}
		</EmptyState>
	</div>
</PageFrame>
