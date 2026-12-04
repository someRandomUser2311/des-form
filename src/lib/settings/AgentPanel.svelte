<!-- Settings → Agent: run limits, and context & compaction (requirements CX-5). -->
<script lang="ts">
	import { Gauge, OctagonAlert, WandSparkles } from '@lucide/svelte';
	import { onMount } from 'svelte';
	import { agentSettings, setAgentSettings, type AgentSettings } from '#lib/ipc/context.ts';
	import { inApp } from '#lib/ipc/llm.ts';
	import { roleSettings } from '#lib/ipc/roles.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	interface Props {
		ongo: (section: string) => void;
	}
	let { ongo }: Props = $props();

	let s = $state<AgentSettings | null>(null);
	let utility = $state<string | null>(null);
	let loadError = $state<string | null>(null);

	onMount(async () => {
		if (!inApp()) {
			loadError = 'Agent settings are set in the Kiln app.';
			return;
		}
		try {
			const [a, r] = await Promise.all([agentSettings(), roleSettings()]);
			s = a;
			utility = r.roles.find((x) => x.role === 'utility')?.effective?.name ?? null;
		} catch (e) {
			loadError = (e as Error).message;
		}
	});

	async function save(patch: Partial<AgentSettings>) {
		if (!s) return;
		try {
			s = await setAgentSettings({ ...s, ...patch });
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	const num = (e: Event) => Number((e.currentTarget as HTMLInputElement).value);
</script>

<div class="sec-head">
	<div class="grow">
		<h2>Agent</h2>
		<p class="muted">Limits and behaviour for Kiln's built-in agent loop.</p>
	</div>
</div>

{#if loadError}
	<div class="callout warning"><OctagonAlert /><span class="small">{loadError}</span></div>
{:else if s}
	<div class="card">
		<div class="set-row">
			<div class="lbl"><b>Max steps per run</b><span>Each model call plus its tool calls counts as one step. The run stops and offers Continue.</span></div>
			<div class="ctl"><input class="input num" type="number" min="1" max="200" aria-label="Max steps per run" value={s.maxSteps} onchange={(e) => save({ maxSteps: num(e) })} /></div>
		</div>
		<div class="set-row">
			<div class="lbl"><b>Max tokens per run</b><span>Input and output across all steps.</span></div>
			<div class="ctl"><input class="input num wide" type="number" min="10000" max="10000000" step="10000" aria-label="Max tokens per run" value={s.maxTokens} onchange={(e) => save({ maxTokens: num(e) })} /></div>
		</div>
		<div class="set-row">
			<div class="lbl">
				<b>Ask before overwriting manual edits</b><span>If the agent wants to change something you edited by hand (text, a style, a link or image), it stops and asks first.</span>
			</div>
			<div class="ctl">
				<label class="switch"><input type="checkbox" aria-label="Ask before overwriting manual edits" checked={s.askBeforeOverwrite} onchange={(e) => save({ askBeforeOverwrite: (e.currentTarget as HTMLInputElement).checked })} /><span></span></label>
			</div>
		</div>
	</div>
	<div class="card">
		<div class="card-head"><Gauge size={15} class="muted" /><h3 class="grow">Context &amp; compaction</h3><span class="xs subtle">The chat shows how full the context is, as a %</span></div>
		<div class="set-row">
			<div class="lbl">
				<b>Auto-compact</b><span>When the context reaches the threshold, older messages are summarized. The last turns stay word for word, and you can undo a compaction.</span>
			</div>
			<div class="ctl">
				<label class="switch"><input type="checkbox" aria-label="Auto-compact" checked={s.autoCompact} onchange={(e) => save({ autoCompact: (e.currentTarget as HTMLInputElement).checked })} /><span></span></label>
			</div>
		</div>
		<div class="set-row" class:dim={!s.autoCompact}>
			<div class="lbl"><b>Compact at</b><span>Percent of the acting model's context window. The meter turns amber at 70% and red at 90%.</span></div>
			<div class="ctl">
				<input type="range" class="range" min="50" max="95" step="1" aria-label="Compact at" value={s.compactAt} disabled={!s.autoCompact} oninput={(e) => s && (s.compactAt = num(e))} onchange={(e) => save({ compactAt: num(e) })} />
				<span class="mono small pct">{s.compactAt}%</span>
			</div>
		</div>
		<div class="set-row">
			<div class="lbl"><b>Keep the last turns word for word</b><span>These are never summarized.</span></div>
			<div class="ctl">
				<input class="input num" type="number" min="1" max="20" aria-label="Turns kept word for word" value={s.keepTurns} onchange={(e) => save({ keepTurns: num(e) })} />
				<span class="small muted">turns</span>
			</div>
		</div>
		<div class="set-row">
			<div class="lbl"><b>Compaction runs on</b><span>Uses the Utility role. Change it in Model roles.</span></div>
			<div class="ctl">
				<span class="badge accent"><WandSparkles size={12} />Utility · {utility ?? 'no model'}</span>
				<button class="btn ghost sm" onclick={() => ongo('roles')} data-tip="Pick the Utility model in Model roles">Change</button>
			</div>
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
	.num.wide {
		width: 110px;
	}
	.pct {
		width: 34px;
	}
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
</style>
