<!-- A <select> of every model, grouped by provider, with an "empty" first option. -->
<script lang="ts">
	import type { ModelRow, ProviderRow } from '#lib/ipc/bindings.ts';

	interface Props {
		value: string | null;
		models: ModelRow[];
		providers: ProviderRow[];
		/** Label of the first option (value null), e.g. "Same as Design lead". */
		emptyLabel: string;
		label: string;
		onchange: (id: string | null) => void;
	}

	let { value, models, providers, emptyLabel, label, onchange }: Props = $props();
	const groups = $derived(
		providers.map((p) => ({ p, list: models.filter((m) => m.providerId === p.id) })).filter((g) => g.list.length)
	);
</script>

<select class="select" aria-label={label} value={value ?? ''} onchange={(e) => onchange((e.currentTarget as HTMLSelectElement).value || null)}>
	<option value="">{emptyLabel}</option>
	{#each groups as g (g.p.id)}
		<optgroup label={g.p.name}>
			{#each g.list as m (m.id)}
				<option value={m.id}>{m.name}</option>
			{/each}
		</optgroup>
	{/each}
</select>
