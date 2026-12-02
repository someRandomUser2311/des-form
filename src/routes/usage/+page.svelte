<script lang="ts">
	import { Activity, Download } from '@lucide/svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageFrame from '#lib/ui/PageFrame.svelte';
	import PageHead from '#lib/ui/PageHead.svelte';
</script>

<PageFrame>
	<PageHead title="Usage">
		Tokens come from the usage each provider reports. Calls where a provider reports nothing are
		estimated locally and marked est. Prompts and replies are never stored here.
		{#snippet actions()}
			<button class="btn" disabled><Download />Export CSV</button>
		{/snippet}
	</PageHead>
	<div class="card">
		<EmptyState icon={Activity} title="No requests yet">
			Every model call is logged here with tokens, latency and cost once a provider is connected.
		</EmptyState>
	</div>
</PageFrame>
