<!--
	The composer's model menu (requirements MR-4): Auto with its reason, a role
	or a specific model for this message, plan-then-apply, and "keep for the
	rest of the chat".
-->
<script lang="ts">
	import { Check, ChevronDown, ChevronRight, Cpu, Settings2, SlidersHorizontal } from '@lucide/svelte';
	import type { ModelRow, ProviderRow } from '#lib/ipc/bindings.ts';
	import { ROLES, roleClass, roleName, type Pin, type RoleInfo, type Routed } from '#lib/ipc/roles.ts';
	import PopMenu from '#lib/ui/PopMenu.svelte';

	interface Props {
		routed: Routed | null;
		roles: RoleInfo[];
		models: ModelRow[];
		providers: ProviderRow[];
		/** This message's choice (null: Auto, or the chat's pin). */
		pin: Pin | null;
		/** The chat's pin, kept from an earlier message. */
		chatPin: Pin | null;
		keepPin: boolean;
		planApply: boolean;
		disabled?: boolean;
		onpin: (pin: Pin | null) => void;
		onkeep: (keep: boolean) => void;
		onplan: (on: boolean) => void;
		onproject: () => void;
	}

	let { routed, roles, models, providers, pin, chatPin, keepPin, planApply, disabled = false, onpin, onkeep, onplan, onproject }: Props = $props();

	let anchor = $state<DOMRect | null>(null);
	let showModels = $state(false);
	const current = $derived(pin ?? chatPin);
	const modelOf = (id: string) => models.find((m) => m.id === id);
	const roleModel = (key: string) => roles.find((r) => r.role === key)?.effective?.name ?? 'no model';
	const isRole = (key: string) => current?.kind === 'role' && current.role === key;

	function choose(p: Pin | null) {
		onpin(p);
		anchor = null;
		showModels = false;
	}

	function toggle(e: MouseEvent) {
		anchor = anchor ? null : (e.currentTarget as HTMLElement).getBoundingClientRect();
		showModels = false;
	}
</script>

<button
	class="model-btn"
	aria-label="Who handles this message"
	aria-expanded={!!anchor}
	data-tour="studio.roles"
	data-tip={routed && !current ? `Auto → ${roleName(routed.role)} (${routed.reason}) · click to pin a role or model` : 'Choose who handles this message'}
	data-tip-side="top"
	onclick={toggle}
	{disabled}
>
	{#if !current}
		<span class="role-chip auto">Auto</span>
		{#if routed}<span class="route">→ {roleName(routed.role)}</span>{/if}
	{:else if current.kind === 'role'}
		<span class="role-chip {roleClass(current.role)}">{roleName(current.role)}</span>
		<span class="route mono">{routed?.model?.name ?? ''}</span>
	{:else}
		<span class="role-chip"><Cpu size={11} />Model</span>
		<span class="route mono">{modelOf(current.modelId)?.name ?? 'missing model'}</span>
	{/if}
	<span class="icon-sm"><ChevronDown /></span>
</button>

<PopMenu {anchor} alignRight width={318} onclose={() => (anchor = null)}>
	<div class="menu-label">Who handles this message</div>
	<button class="opt" class:cur={!current} role="menuitemradio" aria-checked={!current} onclick={() => choose(null)}>
		<span class="grow">
			<span class="rm-t"><span class="role-chip auto">Auto</span></span>
			<span class="rm-d">
				Picks a role from what you send.{#if routed && !current}
					Now: {roleName(routed.role)} ({routed.reason}){/if}
			</span>
		</span>
		{#if !current}<span class="icon-sm"><Check /></span>{/if}
	</button>
	<div class="sep"></div>
	{#each ROLES.filter((r) => r.key !== 'utility') as r (r.key)}
		<button class="opt" class:cur={isRole(r.key)} role="menuitemradio" aria-checked={isRole(r.key)} onclick={() => choose({ kind: 'role', role: r.key })}>
			<span class="grow">
				<span class="rm-t"><span class="role-chip {r.cls}">{r.name}</span><span class="mono xs muted truncate">{roleModel(r.key)}</span></span>
				<span class="rm-d">{r.desc}</span>
			</span>
			{#if isRole(r.key)}<span class="icon-sm"><Check /></span>{/if}
		</button>
	{/each}
	<div class="sep"></div>
	<button class="opt row-btn" aria-expanded={showModels} onclick={() => (showModels = !showModels)}>
		<span class="icon-sm"><Cpu /></span><span class="grow">Specific model…</span>
		<span class="icon-sm chev" class:open={showModels}><ChevronRight /></span>
	</button>
	{#if showModels}
		<div class="models">
			{#each providers as p (p.id)}
				{@const list = models.filter((m) => m.providerId === p.id)}
				{#if list.length}
					<div class="menu-label">{p.name}</div>
					{#each list as m (m.id)}
						{@const on = current?.kind === 'model' && current.modelId === m.id}
						<button class="opt row-btn" class:cur={on} role="menuitemradio" aria-checked={on} onclick={() => choose({ kind: 'model', modelId: m.id })} data-tip="Send this message straight to {m.name}" data-tip-side="left">
							<span class="grow mono xs">{m.name}</span>
							{#if on}<span class="icon-sm"><Check /></span>{/if}
						</button>
					{/each}
				{/if}
			{/each}
		</div>
	{/if}
	<div class="sep"></div>
	<label class="toggle" data-tip="The Design lead writes a numbered plan without touching files, then the Editor carries it out" data-tip-side="left">
		<span class="switch"><input type="checkbox" checked={planApply} onchange={(e) => onplan((e.currentTarget as HTMLInputElement).checked)} /><span></span></span>
		<span class="grow">Plan with Design lead, apply with Editor</span>
	</label>
	<label class="toggle" data-tip="Use this choice for every message in this chat until you change it" data-tip-side="left">
		<span class="switch"><input type="checkbox" checked={keepPin} onchange={(e) => onkeep((e.currentTarget as HTMLInputElement).checked)} /><span></span></span>
		<span class="grow">Keep this choice for the rest of the chat</span>
	</label>
	<div class="sep"></div>
	<button
		class="opt row-btn"
		data-tip="Use different models in this project only"
		data-tip-side="left"
		onclick={() => {
			anchor = null;
			onproject();
		}}
	>
		<span class="icon-sm"><SlidersHorizontal /></span><span class="grow">Model roles for this project…</span>
	</button>
	<a class="opt row-btn" href="/settings#roles" onclick={() => (anchor = null)} data-tip="Set each role's model for all projects" data-tip-side="left">
		<span class="icon-sm"><Settings2 /></span><span class="grow">Edit role defaults</span>
	</a>
</PopMenu>

<style>
	.model-btn {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		height: 26px;
		padding: 0 8px;
		border-radius: 6px;
		border: 0;
		background: none;
		color: var(--text-2);
		font-size: 12px;
		cursor: pointer;
		min-width: 0;
		max-width: 220px;
	}
	.model-btn:hover:not(:disabled) {
		background: var(--surface-2);
	}
	.model-btn:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.route {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}
	.route.mono {
		font-family: var(--font-mono);
		font-size: 11px;
	}
	.opt {
		align-items: flex-start !important;
		padding: 7px 8px !important;
		text-align: left;
	}
	.opt.cur {
		background: var(--accent-soft);
	}
	.row-btn {
		align-items: center !important;
	}
	.rm-t {
		display: flex;
		align-items: center;
		gap: 6px;
		font-weight: 560;
		min-width: 0;
	}
	.rm-d {
		display: block;
		font-size: 11.5px;
		color: var(--text-3);
		margin-top: 2px;
		white-space: normal;
	}
	.grow {
		flex: 1;
		min-width: 0;
	}
	.chev {
		transition: transform 0.12s;
	}
	.chev.open {
		transform: rotate(90deg);
	}
	.models {
		max-height: 200px;
		overflow: auto;
	}
	.toggle {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 6px 8px;
		font-size: 12.5px;
		cursor: pointer;
	}
</style>
