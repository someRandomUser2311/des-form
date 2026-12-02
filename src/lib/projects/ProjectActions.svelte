<!--
	Card/row "…" menu plus the Rename, Trash and Export dialogs it opens.
	Use with bind:this and call `show(info, anchorRect)`.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { Copy, Download, Folder, Pencil, SquareArrowOutUpRight, Trash2 } from '@lucide/svelte';
	import { duplicateProject, revealProject, type ProjectInfo } from '#lib/ipc/projects.ts';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import ExportModal from './ExportModal.svelte';
	import RenameModal from './RenameModal.svelte';
	import { projects } from './store.svelte.ts';
	import TrashModal from './TrashModal.svelte';

	let menuFor = $state<ProjectInfo | null>(null);
	let anchor = $state<DOMRect | null>(null);
	let renaming = $state<ProjectInfo | null>(null);
	let trashing = $state<ProjectInfo | null>(null);
	let exporting = $state<ProjectInfo | null>(null);

	export function show(info: ProjectInfo, rect: DOMRect) {
		menuFor = info;
		anchor = rect;
	}

	function close() {
		anchor = null;
	}

	async function duplicate(info: ProjectInfo) {
		try {
			const copy = await duplicateProject(info.project.id);
			projects.upsert(copy);
			toasts.show(`Duplicated as “${copy.project.name}”`, 'success');
		} catch (e) {
			toasts.show(`Couldn't duplicate: ${(e as Error).message}`, 'error');
		}
	}

	function reveal(info: ProjectInfo) {
		revealProject(info.project.id).catch((e) => toasts.show((e as Error).message, 'error'));
	}
</script>

<PopMenu {anchor} alignRight onclose={close}>
	{#if menuFor}
		{@const info = menuFor}
		<button role="menuitem" onclick={() => goto(`/studio/${info.project.id}`)} disabled={info.missing}>
			<SquareArrowOutUpRight />Open
		</button>
		<button role="menuitem" onclick={() => (renaming = info)}><Pencil />Rename</button>
		<button role="menuitem" onclick={() => duplicate(info)} disabled={info.missing}><Copy />Duplicate</button>
		<div class="sep"></div>
		<button role="menuitem" onclick={() => reveal(info)} disabled={info.missing}><Folder />Reveal in Finder</button>
		<button role="menuitem" onclick={() => (exporting = info)} disabled={info.missing}><Download />Export…</button>
		<div class="sep"></div>
		<button role="menuitem" class="danger-item" onclick={() => (trashing = info)}><Trash2 />Move to Trash</button>
	{/if}
</PopMenu>

<RenameModal target={renaming} onclose={() => (renaming = null)} ondone={(i) => projects.upsert(i)} />
<TrashModal target={trashing} onclose={() => (trashing = null)} ondone={(id) => projects.remove(id)} />
<ExportModal target={exporting} onclose={() => (exporting = null)} />

<style>
	.danger-item {
		color: var(--danger) !important;
	}
</style>
