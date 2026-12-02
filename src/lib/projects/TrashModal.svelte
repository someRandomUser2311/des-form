<script lang="ts">
	import { Folder, Trash2 } from '@lucide/svelte';
	import { trashProject, type ProjectInfo } from '#lib/ipc/projects.ts';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	interface Props {
		target: ProjectInfo | null;
		onclose: () => void;
		ondone: (id: string) => void;
	}

	let { target, onclose, ondone }: Props = $props();
	let busy = $state(false);

	async function confirm() {
		if (!target || busy) return;
		busy = true;
		const { id, name } = target.project;
		try {
			await trashProject(id);
			ondone(id);
			onclose();
			toasts.show(`Moved “${name}” to the Trash`, 'success');
		} catch (err) {
			toasts.show(`Couldn't move to Trash: ${(err as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}
</script>

<Modal open={!!target} title={`Move “${target?.project.name ?? ''}” to Trash?`} width={460} {busy} {onclose}>
	<div class="stack">
		<p class="muted">
			The project folder moves to your system Trash. Nothing is deleted permanently — put the folder back and
			import it again to pick up where you left off.
		</p>
		{#if target}
			<div class="callout">
				<span class="icon-sm subtle"><Folder /></span><span class="mono small truncate">{target.folder}</span>
			</div>
		{/if}
	</div>
	{#snippet foot()}
		<button class="btn" onclick={onclose} disabled={busy}>Cancel</button>
		<button class="btn danger solid" onclick={confirm} disabled={busy}><Trash2 />{busy ? 'Moving…' : 'Move to Trash'}</button>
	{/snippet}
</Modal>

<style>
	.stack {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
</style>
