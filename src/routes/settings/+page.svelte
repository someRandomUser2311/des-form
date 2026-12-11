<script lang="ts">
	import {
		Bot,
		Cpu,
		HardDrive,
		Info,
		MousePointer2,
		Plug,
		Route,
		Shield,
		SunMoon
	} from '@lucide/svelte';
	import type { Component } from 'svelte';
	import { onMount } from 'svelte';
	import { replaceState } from '$app/navigation';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { appInfo, type AppInfo } from '#lib/ipc/app.ts';
	import { previewApi, type AssetMode } from '#lib/ipc/preview.ts';
	import { commands } from '#lib/ipc/bindings.ts';
	import { isTauri } from '@tauri-apps/api/core';
	import ProvidersPanel from '#lib/settings/ProvidersPanel.svelte';
	import ModelsPanel from '#lib/settings/ModelsPanel.svelte';
	import RolesPanel from '#lib/settings/RolesPanel.svelte';
	import AgentPanel from '#lib/settings/AgentPanel.svelte';
	import StoragePanel from '#lib/settings/StoragePanel.svelte';
	import UsageLogsCard from '#lib/settings/UsageLogsCard.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { theme } from '#lib/shell/theme.svelte.ts';
	import { help } from '#lib/tour/tour.svelte.ts';
	import type { ThemeMode } from '#lib/shell/theme.ts';

	type Section = {
		key: string;
		label: string;
		icon: Component;
		group: 'Models' | 'App';
		blurb: string;
		milestone?: string;
	};

	const sections: Section[] = [
		{ key: 'providers', label: 'Providers', icon: Plug, group: 'Models', blurb: 'LiteLLM / OpenAI-compatible and Azure OpenAI endpoints. Keys are saved encrypted on this Mac.' },
		{ key: 'models', label: 'Models', icon: Cpu, group: 'Models', blurb: 'Capabilities, context windows and prices for each model.' },
		{ key: 'roles', label: 'Model roles', icon: Route, group: 'Models', blurb: 'Which model leads design, makes small edits, reads images, writes motion and does utility work.' },
		{ key: 'agent', label: 'Agent', icon: Bot, group: 'Models', blurb: 'Step and token limits, context and compaction.' },
		{ key: 'editor', label: 'Editor & preview', icon: MousePointer2, group: 'App', blurb: 'Selection, manual edits and preview behaviour.', milestone: 'M7' },
		{ key: 'privacy', label: 'Privacy & network', icon: Shield, group: 'App', blurb: 'What the design preview may load from the internet, and the usage log.' },
		{ key: 'appearance', label: 'Appearance', icon: SunMoon, group: 'App', blurb: 'Theme, tooltips and guided tours.' },
		{ key: 'storage', label: 'Storage', icon: HardDrive, group: 'App', blurb: 'Everything is on this Mac: projects, history, library and the database.' },
		{ key: 'about', label: 'About', icon: Info, group: 'App', blurb: 'Version and licences.' }
	];

	let current = $state('providers');
	const section = $derived(sections.find((s) => s.key === current) ?? sections[0]);
	let info = $state<AppInfo | null>(null);
	let assetMode = $state<AssetMode>('fullyLocal');

	const assetModes: [AssetMode, string, string][] = [
		['fullyLocal', 'Fully local', 'Only the project’s own files load. Remote images and fonts show as missing.'],
		['allowHttpsAssets', 'Allow https images & fonts', 'Also load images, fonts and stylesheets from https:// URLs. Scripts always stay local.']
	];

	async function setAssetMode(mode: AssetMode) {
		try {
			await previewApi().setAssetMode(mode);
			assetMode = mode;
			toasts.show(mode === 'fullyLocal' ? 'Preview: fully local' : 'Preview: https images & fonts allowed', 'success');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	const THEME_TIPS: Record<ThemeMode, string> = { system: 'Follow macOS light and dark mode', light: 'Always light', dark: 'Always dark' };
	const themes: [ThemeMode, string][] = [
		['system', 'System'],
		['light', 'Light'],
		['dark', 'Dark']
	];

	onMount(() => {
		const hash = location.hash.slice(1);
		if (sections.some((s) => s.key === hash)) current = hash;
		appInfo().then((i: AppInfo | null) => (info = i));
		if (isTauri()) commands.previewAssetMode().then((m) => (assetMode = m));
	});

	function go(key: string) {
		current = key;
		replaceState(`#${key}`, {});
	}
</script>

<main class="main">
	<div class="titlebar" data-tauri-drag-region>
		<h3>Settings</h3>
		<span class="spacer"></span>
		<span class="xs subtle">Changes save automatically</span>
	</div>
	<div class="settings">
		<nav class="snav">
			{#each ['Models', 'App'] as group (group)}
				<div class="grp">{group}</div>
				{#each sections.filter((s) => s.group === group) as s (s.key)}
					<button class:on={current === s.key} onclick={() => go(s.key)} data-tip={s.blurb} data-tip-side="right"><s.icon />{s.label}</button>
				{/each}
			{/each}
		</nav>
		<div class="spanel">
			<div class="spanel-inner">
				{#if section.key === 'providers'}
					<ProvidersPanel />
				{:else if section.key === 'models'}
					<ModelsPanel />
				{:else if section.key === 'roles'}
					<RolesPanel />
				{:else if section.key === 'agent'}
					<AgentPanel ongo={go} />
				{:else}
					<div class="sec-head">
						<div class="grow">
							<h2>{section.label}</h2>
							<p class="muted">{section.blurb}</p>
						</div>
					</div>
				{/if}

				{#if section.key === 'providers' || section.key === 'models' || section.key === 'roles' || section.key === 'agent'}
					<!-- rendered above -->
				{:else if section.key === 'privacy'}
					<div class="card">
						<div class="set-row">
							<div class="lbl">
								<b>Preview assets</b><span>Applies to every project’s preview. Exported files are not affected.</span>
							</div>
						</div>
						{#each assetModes as [mode, label, hint] (mode)}
							<label class="set-row radio-row">
								<input type="radio" name="asset-mode" checked={assetMode === mode} onchange={() => setAssetMode(mode)} />
								<div class="lbl"><b>{label}</b><span>{hint}</span></div>
							</label>
						{/each}
					</div>
					<UsageLogsCard />
				{:else if section.key === 'appearance'}
					<div class="card">
						<div class="set-row">
							<div class="lbl"><b>Theme</b><span>System follows macOS light and dark mode.</span></div>
							<div class="ctl">
								<div class="seg">
									{#each themes as [mode, label] (mode)}
										<button class:on={theme.mode === mode} onclick={() => theme.set(mode)} data-tip={THEME_TIPS[mode]}>{label}</button>
									{/each}
								</div>
							</div>
						</div>
					</div>
					<div class="card">
						<div class="set-row">
							<div class="lbl"><b>Tooltips</b><span>A short note on what a button or control does, on hover or keyboard focus.</span></div>
							<div class="ctl">
								<label class="switch"><input type="checkbox" aria-label="Show tooltips" checked={help.tips} onchange={(e) => help.setTips(e.currentTarget.checked)} /><span></span></label>
							</div>
						</div>
						<div class="set-row">
							<div class="lbl">
								<b>Guided tours</b><span>A short walk through Kiln and the Studio. Each plays once, the first time you open that screen; replay them from Help in the sidebar.</span>
							</div>
							<div class="ctl">
								<button
									class="btn sm"
									disabled={!help.seen.length}
									data-tip="Play each tour again the next time its screen opens"
									onclick={() => {
										help.resetTours();
										toasts.show('Tours will play again', 'success');
									}}>Show tours again</button
								>
							</div>
						</div>
					</div>
				{:else if section.key === 'storage'}
					<StoragePanel />
				{:else if section.key === 'about'}
					<div class="card">
						<div class="set-row">
							<div class="brand-mark big">K</div>
							<div class="lbl">
								<b>Kiln</b>
								<span>
									{#if info}Version {info.version} · Tauri {info.tauriVersion} · {info.os} {info.arch}{:else}Version
										unknown (running outside the app){/if}
								</span>
							</div>
						</div>
						<div class="set-row">
							<div class="lbl">
								<b>Updates</b><span>Kiln is installed from a DMG by hand. There is no auto-updater.</span>
							</div>
						</div>
						<div class="set-row" data-testid="about-license">
							<div class="lbl">
								<b>License</b><span>MIT License · Copyright (c) 2026 someRandomUser2311. Open-source libraries keep their own licenses.</span>
							</div>
						</div>
					</div>
				{:else}
					<div class="card">
						<EmptyState icon={section.icon} title="Not built yet">
							This section arrives in milestone {section.milestone}.
						</EmptyState>
					</div>
				{/if}
			</div>
		</div>
	</div>
</main>

<style>
	.settings {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: 208px 1fr;
	}
	.snav {
		padding: 4px 10px 24px;
		display: flex;
		flex-direction: column;
		gap: 1px;
		border-right: 1px solid var(--border);
		overflow: auto;
	}
	.snav button {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 7px 9px;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--text-2);
		cursor: pointer;
		text-align: left;
		font-weight: 520;
	}
	.snav button:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.snav button.on {
		background: var(--surface-2);
		color: var(--text);
		font-weight: 600;
	}
	.snav .grp {
		padding: 14px 9px 5px;
		font-size: 11px;
		font-weight: 600;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.spanel {
		overflow: auto;
	}
	.spanel-inner {
		max-width: 860px;
		padding: 8px 36px 64px;
		display: flex;
		flex-direction: column;
		gap: 22px;
	}
	.sec-head {
		display: flex;
		align-items: flex-end;
		gap: 12px;
	}
	.sec-head p {
		margin-top: 4px;
	}
	.set-row {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--border);
	}
	.set-row:last-child {
		border-bottom: 0;
	}
	.set-row .lbl {
		flex: 1;
		min-width: 0;
	}
	.set-row .lbl b {
		display: block;
		font-weight: 560;
	}
	.set-row .lbl span {
		font-size: 12px;
		color: var(--text-3);
	}
	.set-row .ctl {
		flex: none;
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.radio-row {
		cursor: pointer;
	}
	.radio-row input {
		accent-color: var(--accent);
		margin: 0;
	}
	.brand-mark.big {
		width: 40px;
		height: 40px;
		border-radius: 10px;
		font-size: 18px;
	}
</style>
