<script lang="ts">
	import { Palette } from '@lucide/svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
</script>

<PageFrame>
	<PageHead title="Design systems">
		Every design reads the active system's <code>DESIGN.md</code> and tokens, so the agent stays on brand.
	</PageHead>
	<div class="card">
		<EmptyState icon={Palette} title="Design systems arrive with projects">
			Bundled systems (and importing your own) land with the projects milestone.
		</EmptyState>
	</div>
</PageFrame>
