<script lang="ts">
	import { FolderOpen, MousePointer2, MousePointerClick, RotateCw } from '@lucide/svelte';
	import { isTauri } from '@tauri-apps/api/core';
	import { onMount } from 'svelte';
	import type { PreviewMode } from '#lib/bridge/protocol.ts';
	import { previewApi, type AssetMode, type OpenedFolder } from '#lib/ipc/preview.ts';
	import Canvas from '#lib/studio/canvas/Canvas.svelte';

	const api = previewApi();
	let origin = $state('');
	let project = $state<OpenedFolder | null>(null);
	let mode = $state<PreviewMode>('select');
	let assetMode = $state<AssetMode>('fullyLocal');
	let reloadToken = $state(0);
	let path = $state('');
	let error = $state('');
	type Line = { at: string; text: string; level: 'info' | 'warn' | 'error' };
	let log = $state<Line[]>([]);

	function addLog(text: string, level: Line['level'] = 'info') {
		log = [{ at: new Date().toLocaleTimeString(), text, level }, ...log].slice(0, 200);
		api.log(`[${level}] ${text}`);
	}

	async function open(p: string) {
		error = '';
		try {
			project = await api.openFolder(p);
			addLog(`Opened ${project.root} as ${project.id}`);
		} catch (e) {
			error = (e as Error).message;
		}
	}

	async function pickFolder() {
		if (!isTauri()) return;
		const { open: openDialog } = await import('@tauri-apps/plugin-dialog');
		const dir = await openDialog({ directory: true, multiple: false, title: 'Open a design folder' });
		if (typeof dir === 'string') await open(dir);
	}

	async function setAssets(m: AssetMode) {
		assetMode = m;
		await api.setAssetMode(m);
		addLog(`Preview assets: ${m === 'fullyLocal' ? 'Fully local' : 'Allow https images & fonts'}`);
		reloadToken++;
	}

	onMount(() => {
		// Spike probes in the fixture site post their results here.
		const onMessage = (e: MessageEvent) => {
			const data = e.data as { kilnProbe?: Record<string, { pass: boolean; detail: string }>; page?: string };
			if (!data?.kilnProbe || typeof data.kilnProbe !== 'object') return;
			for (const [name, r] of Object.entries(data.kilnProbe)) {
				addLog(`probe ${r.pass ? 'PASS' : 'FAIL'} ${name}: ${r.detail}`, r.pass ? 'info' : 'error');
			}
		};
		addEventListener('message', onMessage);
		(async () => {
			try {
				origin = await api.origin();
				// `?folder=/abs/path` opens a specific folder (used by the e2e tests).
				const wanted = new URL(location.href).searchParams.get('folder');
				if (wanted) return void (await open(wanted));
				const first = await api.initialFolder();
				if (first) {
					project = first;
					addLog(`Opened ${first.root} as ${first.id} (${api.kind})`);
				}
			} catch (e) {
				error =
					api.kind === 'devserver'
						? 'Start the preview dev server: cargo run -p preview-devserver -- tests/fixtures/spike-site'
						: (e as Error).message;
			}
		})();
		return () => removeEventListener('message', onMessage);
	});
</script>

<main class="main">
	<div class="titlebar has-traffic" data-tauri-drag-region>
		<h3>Preview spike</h3>
		{#if project}<span class="badge">{project.name}</span>{/if}
		<span class="spacer"></span>
		<div class="seg sm">
			<button class:on={mode === 'select'} onclick={() => (mode = 'select')}><MousePointerClick />Select</button>
			<button class:on={mode === 'interact'} onclick={() => (mode = 'interact')}><MousePointer2 />Interact</button>
		</div>
		<div class="seg sm">
			<button class:on={assetMode === 'fullyLocal'} onclick={() => setAssets('fullyLocal')}>Fully local</button>
			<button class:on={assetMode === 'allowHttpsAssets'} onclick={() => setAssets('allowHttpsAssets')}>Allow https</button>
		</div>
		<button class="btn sm" onclick={() => reloadToken++} disabled={!project}><RotateCw />Reload</button>
	</div>
	<div class="body">
		<div class="stage">
			{#if project && origin && project.entry}
				<Canvas {api} {origin} projectId={project.id} entry={project.entry} {mode} {reloadToken} onEvent={addLog} />
			{:else}
				<div class="open card card-pad">
					<h2>Open a folder</h2>
					<p class="muted small">Any folder with an <code>index.html</code>. Try <code>tests/fixtures/spike-site</code>.</p>
					<div class="row">
						<input class="input mono" bind:value={path} placeholder="/absolute/path/to/folder" />
						<button class="btn primary" onclick={() => open(path)} disabled={!path.trim()}>Open</button>
						{#if isTauri()}<button class="btn" onclick={pickFolder}><FolderOpen />Choose…</button>{/if}
					</div>
					{#if project && !project.entry}<p class="small" style="color:var(--danger)">That folder has no HTML file.</p>{/if}
					{#if error}<p class="small" style="color:var(--danger)">{error}</p>{/if}
				</div>
			{/if}
		</div>
		<aside class="log">
			<div class="log-head small"><b>Events</b><span class="subtle xs">{api.kind}</span></div>
			<ol class="selectable">
				{#each log as l, i (i + l.at + l.text)}
					<li class="xs mono {l.level}"><span class="subtle">{l.at}</span> {l.text}</li>
				{/each}
			</ol>
		</aside>
	</div>
</main>

<style>
	.titlebar h3 {
		margin-right: 4px;
	}
	.body {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: 1fr 340px;
	}
	.stage {
		display: flex;
		min-width: 0;
		min-height: 0;
	}
	.open {
		margin: 48px auto;
		width: min(560px, 90%);
		display: flex;
		flex-direction: column;
		gap: 10px;
		align-self: flex-start;
	}
	.log {
		border-left: 1px solid var(--border);
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--surface);
	}
	.log-head {
		display: flex;
		justify-content: space-between;
		padding: 10px 12px;
		border-bottom: 1px solid var(--border);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 6px 12px;
		overflow: auto;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	li {
		word-break: break-word;
	}
	li.warn {
		color: var(--warning);
	}
	li.error {
		color: var(--danger);
	}
</style>
