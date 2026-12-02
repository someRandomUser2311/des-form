<script lang="ts">
	import { BookOpen } from '@lucide/svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
</script>

<PageFrame>
	<PageHead title="Skills & templates">
		Skills tell the agent <i>how</i> to work. Templates give it a starting layout. Both are plain folders
		you can read and edit.
	</PageHead>
	<div class="card">
		<EmptyState icon={BookOpen} title="Nothing in the library yet">
			Skills and templates are added in a later milestone.
		</EmptyState>
	</div>
</PageFrame>
