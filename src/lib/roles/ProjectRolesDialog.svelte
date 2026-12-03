<!-- Per-project model roles (requirements MR-3) and plan-then-apply. -->
<script lang="ts">
	import { TriangleAlert } from '@lucide/svelte';
	import type { ModelRow, ProviderRow } from '#lib/ipc/bindings.ts';
	import { ROLES, setProjectPlanApply, setRoleModel, sourceLabel, type ProjectRoles } from '#lib/ipc/roles.ts';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import ModelSelect from './ModelSelect.svelte';

	interface Props {
		open: boolean;
		projectId: string;
		roles: ProjectRoles | null;
		models: ModelRow[];
		providers: ProviderRow[];
		onchanged: () => void;
		onclose: () => void;
	}

	let { open, projectId, roles, models, providers, onchanged, onclose }: Props = $props();

	async function setModel(role: (typeof ROLES)[number]['key'], id: string | null) {
		try {
			await setRoleModel(projectId, role, id);
			onchanged();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function setPlan(v: string) {
		try {
			await setProjectPlanApply(projectId, v === 'on' ? true : v === 'off' ? false : null);
			onchanged();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	/** What "App default" resolves to, for the empty option's label. */
	function appDefault(role: string): string {
		const info = roles?.roles.find((r) => r.role === role);
		if (!info || info.source === 'project') return 'App default';
		return info.effective ? `App default (${info.effective.name})` : 'App default (none)';
	}
</script>

<Modal {open} title="Model roles for this project" subtitle="Overrides the app defaults from Settings → Model roles for this project only." width={600} {onclose}>
	{#if roles}
		<div class="rows">
			{#each ROLES as r (r.key)}
				{@const info = roles.roles.find((x) => x.role === r.key)}
				<div class="row-r">
					<div class="who">
						<span class="role-chip {r.cls}">{r.name}</span>
						{#if info?.effective}
							<span class="xs subtle">uses <span class="mono">{info.effective.name}</span> · {sourceLabel(info.source)}</span>
						{/if}
					</div>
					<ModelSelect
						label="{r.name} model for this project"
						value={info?.modelId ?? null}
						{models}
						{providers}
						emptyLabel={appDefault(r.key)}
						onchange={(id) => void setModel(r.key, id)}
					/>
					{#each info?.warnings ?? [] as w (w)}
						<div class="warn xs"><span class="icon-sm"><TriangleAlert /></span>{w}</div>
					{/each}
				</div>
			{/each}
			<div class="row-r">
				<div class="who"><b class="small">Plan with Design lead, apply with Editor</b></div>
				<select
					class="select"
					aria-label="Plan then apply for this project"
					value={roles.planApply === null ? 'follow' : roles.planApply ? 'on' : 'off'}
					onchange={(e) => void setPlan((e.currentTarget as HTMLSelectElement).value)}
				>
					<option value="follow">Follow Settings ({roles.routing.planApply ? 'on' : 'off'})</option>
					<option value="on">On for this project</option>
					<option value="off">Off for this project</option>
				</select>
			</div>
		</div>
	{/if}
	{#snippet foot()}
		<button class="btn primary" onclick={onclose}>Done</button>
	{/snippet}
</Modal>

<style>
	.rows {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.row-r {
		display: grid;
		grid-template-columns: 1fr 240px;
		gap: 4px 12px;
		align-items: center;
	}
	.who {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 3px;
		min-width: 0;
	}
	.warn {
		grid-column: 1 / -1;
		display: flex;
		align-items: center;
		gap: 6px;
		color: var(--warning);
	}
</style>
