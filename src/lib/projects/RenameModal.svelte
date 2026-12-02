<script lang="ts">
	import { renameProject, type ProjectInfo } from '#lib/ipc/projects.ts';
	import Modal from '#lib/ui/Modal.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	interface Props {
		target: ProjectInfo | null;
		onclose: () => void;
		ondone: (info: ProjectInfo) => void;
	}

	let { target, onclose, ondone }: Props = $props();
	let name = $state('');
	let busy = $state(false);

	$effect(() => {
		if (target) name = target.project.name;
	});

	const trimmed = $derived(name.trim());
	const valid = $derived(trimmed.length > 0 && trimmed.length <= 120 && trimmed !== target?.project.name);

	async function save(e?: Event) {
		e?.preventDefault();
		if (!target || !valid || busy) return;
		busy = true;
		try {
			ondone(await renameProject(target.project.id, trimmed));
			onclose();
		} catch (err) {
			toasts.show(`Couldn't rename: ${(err as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}
</script>

<Modal open={!!target} title="Rename project" width={420} {busy} {onclose}>
	<form class="field" onsubmit={save}>
		<label class="label" for="rename-input">Name</label>
		<input class="input" id="rename-input" bind:value={name} maxlength="120" autocomplete="off" />
		<span class="hint">The project folder on disk is renamed too, when it lives in your Kiln Projects folder.</span>
	</form>
	{#snippet foot()}
		<button class="btn" onclick={onclose} disabled={busy}>Cancel</button>
		<button class="btn primary" onclick={save} disabled={!valid || busy}>{busy ? 'Renaming…' : 'Rename'}</button>
	{/snippet}
</Modal>
