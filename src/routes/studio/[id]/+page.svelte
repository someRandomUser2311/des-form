<script lang="ts">
	import { page } from '$app/state';
	import { ArrowLeft, MousePointerClick } from '@lucide/svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
</script>

<main class="main">
	<div class="titlebar has-traffic" data-tauri-drag-region>
		<a class="btn ghost sm" href="/projects"><ArrowLeft />Projects</a>
		<span class="spacer"></span>
		<span class="xs subtle mono">{page.params.id}</span>
	</div>
	<div class="page">
		<EmptyState icon={MousePointerClick} title="Studio">
			Chat, canvas, inspector and comments arrive in milestones M1–M9.
		</EmptyState>
	</div>
</main>
