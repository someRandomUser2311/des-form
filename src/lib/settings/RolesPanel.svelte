<!-- Settings → Model roles: app-wide role models, capability warnings, Auto routing. -->
<script lang="ts">
	import { BookOpen, Brain, CircleCheck, Eye, Info, OctagonAlert, Pencil, RotateCcw, Route, Sparkles, TriangleAlert, WandSparkles } from '@lucide/svelte';
	import { onMount, type Component } from 'svelte';
	import { inApp, listModels, listProviders, type ModelRow, type ProviderRow } from '#lib/ipc/llm.ts';
	import { ROLES, resetRoles, roleSettings, setRoleModel, setRouting, sourceLabel, type AgentRole, type RoleSettings, type Routing } from '#lib/ipc/roles.ts';
	import ModelSelect from '#lib/roles/ModelSelect.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { tokens } from './format.ts';

	let settings = $state<RoleSettings | null>(null);
	let models = $state<ModelRow[]>([]);
	let providers = $state<ProviderRow[]>([]);
	let loadError = $state<string | null>(null);

	const ICONS: Record<AgentRole, Component> = { lead: Brain, editor: Pencil, vision: Eye, motion: Sparkles, utility: WandSparkles };

	async function load() {
		if (!inApp()) {
			loadError = 'Model roles are set in the Kiln app.';
			return;
		}
		try {
			const [s, m, p] = await Promise.all([roleSettings(), listModels(), listProviders()]);
			settings = s;
			models = m;
			providers = p;
			loadError = null;
		} catch (e) {
			loadError = (e as Error).message;
		}
	}
	onMount(load);

	async function pick(role: AgentRole, id: string | null) {
		try {
			await setRoleModel(null, role, id);
			const name = id ? models.find((m) => m.id === id)?.name : role === 'lead' ? 'the default model' : 'same as Design lead';
			toasts.show(`${ROLES.find((r) => r.key === role)?.name} → ${name}`);
			await load();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function saveRouting(patch: Partial<Routing>) {
		if (!settings) return;
		const next = { ...settings.routing, ...patch };
		settings.routing = next;
		try {
			await setRouting(next);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
			await load();
		}
	}

	async function reset() {
		try {
			await resetRoles();
			toasts.show('Roles reset: every role uses the default model');
			await load();
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	function emptyLabel(role: AgentRole): string {
		if (role !== 'lead') return 'Same as Design lead';
		const info = settings?.roles.find((r) => r.role === 'lead');
		return info?.source === 'defaultModel' && info.effective ? `Default model (${info.effective.name})` : 'Default model';
	}

	const num = (e: Event) => Number((e.currentTarget as HTMLInputElement).value);
	const checked = (e: Event) => (e.currentTarget as HTMLInputElement).checked;
</script>

<div class="sec-head">
	<div class="grow">
		<h2>Model roles</h2>
		<p class="muted">
			Decide which model does what. A project can override any role, and the model menu next to Send can switch the model for a single
			message.
		</p>
	</div>
	<button class="btn" onclick={reset} disabled={!settings} data-tip="Clear role models and restore the default routing"><RotateCcw />Reset</button>
</div>

{#if loadError}
	<div class="callout warning"><OctagonAlert /><span class="small">{loadError}</span></div>
{:else if settings}
	<div class="card">
		{#each ROLES as r (r.key)}
			{@const info = settings.roles.find((x) => x.role === r.key)}
			{@const Icon = ICONS[r.key]}
			<div class="role-card">
				<div class="role-ic {r.cls}"><Icon size={17} /></div>
				<div class="min0">
					<div class="row-t">
						<h3>{r.name}</h3>
						{#each r.needs as n (n)}
							<span class="badge">{n === 'tools' ? 'Tool calling' : 'Image input'}</span>
						{:else}
							<span class="badge">Any chat model</span>
						{/each}
					</div>
					<p class="small muted desc">{r.desc}</p>
				</div>
				<div class="min0">
					<ModelSelect
						label="{r.name} model"
						value={info?.modelId ?? null}
						{models}
						{providers}
						emptyLabel={emptyLabel(r.key)}
						onchange={(id) => void pick(r.key, id)}
					/>
					{#if !info?.effective}
						<div class="role-check warn"><TriangleAlert size={14} /><span>No model. Add a provider and choose a default model.</span></div>
					{:else if info.warnings.length}
						{#each info.warnings as w (w)}
							<div class="role-check warn"><TriangleAlert size={14} /><span>{w}</span></div>
						{/each}
					{:else}
						<div class="role-check ok">
							<CircleCheck size={14} />
							<span>
								{info.effective.name}{info.source !== 'app' ? ` (${sourceLabel(info.source)})` : ''} · {info.effective.contextWindow
									? `${tokens(info.effective.contextWindow)} context`
									: 'context unknown'}
							</span>
						</div>
					{/if}
				</div>
			</div>
		{/each}
	</div>

	<div class="card">
		<div class="card-head"><Route size={15} class="muted" /><h3 class="grow">Auto routing</h3><span class="xs subtle">When the chat's model menu is set to Auto</span></div>
		<div class="set-row">
			<div class="lbl">
				<b>Small edits go to the Editor</b>
				<span>Requests scoped to this many selected elements or comments (or fewer) use the Editor. New briefs, page-wide changes and open-ended requests use the Design lead; motion requests use Motion.</span>
			</div>
			<div class="ctl">
				<input class="input num" type="number" min="1" max="50" aria-label="Editor element limit" value={settings.routing.editorMaxTargets} onchange={(e) => saveRouting({ editorMaxTargets: num(e) })} />
				<span class="small muted">elements</span>
			</div>
		</div>
		<div class="set-row">
			<div class="lbl">
				<b>Escalate to Design lead when an edit grows beyond its scope</b>
				<span>The Editor can ask for the Design lead, and Kiln stops it before a change that goes past the limits below. The chat then offers "Escalate to Design lead".</span>
			</div>
			<div class="ctl">
				<label class="switch"><input type="checkbox" aria-label="Escalate" checked={settings.routing.escalate} onchange={(e) => saveRouting({ escalate: checked(e) })} /><span></span></label>
			</div>
		</div>
		<div class="set-row" class:dim={!settings.routing.escalate}>
			<div class="lbl"><b>The Editor's scope</b><span>Files it may change and lines it may add or remove in one run.</span></div>
			<div class="ctl">
				<input class="input num" type="number" min="1" max="20" aria-label="Editor file limit" value={settings.routing.editorMaxFiles} onchange={(e) => saveRouting({ editorMaxFiles: num(e) })} />
				<span class="small muted">files</span>
				<input class="input num" type="number" min="10" max="5000" step="10" aria-label="Editor line limit" value={settings.routing.editorMaxLines} onchange={(e) => saveRouting({ editorMaxLines: num(e) })} />
				<span class="small muted">lines</span>
			</div>
		</div>
		<div class="set-row">
			<div class="lbl">
				<b>Plan with Design lead, apply with Editor</b>
				<span>For requests that go to the Design lead: it writes a short plan and the Editor carries it out. Projects and single messages can turn this on or off.</span>
			</div>
			<div class="ctl">
				<label class="switch"><input type="checkbox" aria-label="Plan then apply" checked={settings.routing.planApply} onchange={(e) => saveRouting({ planApply: checked(e) })} /><span></span></label>
			</div>
		</div>
		<div class="set-row">
			<div class="lbl">
				<b>Describe images with Vision when the acting model can't read them</b>
				<span>Screenshots and reference images go to the Vision model first; its description is passed on as text.</span>
			</div>
			<div class="ctl">
				<label class="switch"><input type="checkbox" aria-label="Vision pre-pass" checked={settings.routing.visionPrepass} onchange={(e) => saveRouting({ visionPrepass: checked(e) })} /><span></span></label>
			</div>
		</div>
	</div>
	<div class="callout">
		<Info class="muted" />
		<div class="small muted">
			<b>Per project:</b> in the Studio, open the model menu next to Send → <b>Model roles for this project…</b>. Every reply shows which role and model
			produced it, including sub-steps like Vision reading images. <BookOpen size={12} /> Utility also names chats and revisions.
		</div>
	</div>
{/if}

<style>
	.sec-head {
		display: flex;
		align-items: flex-end;
		gap: 8px;
	}
	.sec-head p {
		margin-top: 4px;
	}
	.role-card {
		display: grid;
		grid-template-columns: 34px 1fr 280px;
		gap: 14px;
		align-items: start;
		padding: 16px;
		border-bottom: 1px solid var(--border);
	}
	.role-card:last-child {
		border-bottom: 0;
	}
	.role-ic {
		width: 34px;
		height: 34px;
		border-radius: 9px;
		display: grid;
		place-items: center;
		background: var(--surface-2);
		color: var(--text-2);
	}
	.role-ic.lead {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.role-ic.editor {
		background: var(--success-soft);
		color: var(--success);
	}
	.role-ic.vision {
		background: var(--warning-soft);
		color: var(--warning);
	}
	.role-ic.motion {
		background: color-mix(in srgb, #a855f7 16%, transparent);
		color: #9b4dea;
	}
	.row-t {
		display: flex;
		align-items: center;
		gap: 6px;
		flex-wrap: wrap;
	}
	.row-t h3 {
		font-size: 14px;
		margin: 0;
	}
	.desc {
		margin-top: 4px;
	}
	.min0 {
		min-width: 0;
	}
	.min0 :global(.select) {
		width: 100%;
	}
	.role-check {
		display: flex;
		align-items: flex-start;
		gap: 6px;
		font-size: 12px;
		margin-top: 6px;
	}
	.role-check :global(svg) {
		flex: none;
		margin-top: 1px;
	}
	.role-check.ok {
		color: var(--success);
	}
	.role-check.warn {
		color: var(--warning);
	}
	.set-row {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 12px 16px;
		border-bottom: 1px solid var(--border);
	}
	.set-row:last-child {
		border-bottom: 0;
	}
	.set-row.dim {
		opacity: 0.5;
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
	.num {
		width: 72px;
		text-align: right;
	}
</style>
