<script lang="ts">
	import {
		ArrowUp,
		BookOpen,
		Brain,
		ChevronRight,
		Clock,
		Copy,
		FilePen,
		FilePlus,
		FileSearch,
		FolderOpen,
		FolderTree,
		LoaderCircle,
		Pencil,
		Play,
		RotateCcw,
		RotateCw,
		Square,
		TriangleAlert
	} from '@lucide/svelte';
	import { tick, type Component } from 'svelte';
	import {
		agentCancel,
		agentSend,
		chatTranscript,
		continuePrompt,
		undoRun,
		type ChatEvent,
		type ModelRow,
		type RunRow,
		type ToolCallRow
	} from '#lib/ipc/agent.ts';
	import type { HistoryChange, HistoryState } from '#lib/ipc/projects.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { renderMarkdown } from './markdown.ts';
	import {
		applyEvent,
		buildTurns,
		displayText,
		formatDuration,
		formatTokens,
		toolVerb,
		type Turn
	} from './transcript.ts';

	interface Props {
		projectId: string;
		/** The brief from Home; sent automatically when the chat is empty. */
		brief: string | null;
		folder: string;
		onReveal: () => void;
		/** The agent wrote files. */
		onFiles: (paths: string[]) => void;
		/** Undo/redo state changed (a run finished). */
		onHistory: (h: HistoryState) => void;
		/** A run was undone: files on disk changed. */
		onUndone: (r: HistoryChange) => void;
		onOpenFile: (path: string) => void;
	}

	let { projectId, brief, folder, onReveal, onFiles, onHistory, onUndone, onOpenFile }: Props = $props();

	/** Briefs already sent this session (the Studio may be reopened before the run is saved). */
	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- bookkeeping, never rendered
	const autoSent = new Set<string>();

	let turns = $state<Turn[]>([]);
	let title = $state('Chat');
	let model = $state<ModelRow | null>(null);
	let loaded = $state(false);
	let loadError = $state<string | null>(null);
	let draft = $state('');
	let sending = $state(false);
	let undone = $state<string[]>([]);
	let undoing = $state<string | null>(null);
	let msgsEl: HTMLDivElement | undefined = $state();
	let stick = true;
	let sendSeq = 0;
	let loadedFor: string | null = null;

	const running = $derived(sending || turns.at(-1)?.run?.status === 'running');

	function devEmit(detail: Record<string, unknown>) {
		if (import.meta.env.DEV) window.dispatchEvent(new CustomEvent('kiln:studio', { detail }));
	}

	$effect(() => {
		const pid = projectId;
		if (pid !== loadedFor) void load(pid);
	});

	async function load(pid: string) {
		loadedFor = pid;
		loaded = false;
		loadError = null;
		try {
			const t = await chatTranscript(pid);
			if (loadedFor !== pid) return;
			turns = buildTurns(t);
			title = t.chat.title;
			model = t.model;
			loaded = true;
			stick = true;
			void scrollDown(true);
			const b = brief?.trim();
			if (b && !t.messages.length && t.model && !autoSent.has(pid)) {
				autoSent.add(pid);
				void send(b);
			}
		} catch (e) {
			loadError = (e as Error).message;
		}
	}

	async function scrollDown(force = false) {
		await tick();
		if (msgsEl && (stick || force)) msgsEl.scrollTop = msgsEl.scrollHeight;
	}

	function onScroll() {
		if (!msgsEl) return;
		stick = msgsEl.scrollHeight - msgsEl.scrollTop - msgsEl.clientHeight < 40;
	}

	function onEvent(ev: ChatEvent) {
		if (ev.type === 'agent' && ev.event.type === 'filesChanged') {
			onFiles(ev.event.paths);
			devEmit({ type: 'agent-files', paths: ev.event.paths });
			return;
		}
		if (ev.type === 'runFinished') {
			// The command still names the chat and revision; the run itself is over.
			sending = false;
			if (ev.history) onHistory(ev.history);
		}
		if (ev.type === 'named') {
			if (ev.chatTitle) title = ev.chatTitle;
			devEmit({ type: 'agent-named', chatTitle: ev.chatTitle, revisionLabel: ev.revisionLabel });
		}
		if (ev.type === 'runStarted') devEmit({ type: 'agent-run', phase: 'started', runId: ev.run.id });
		if (ev.type === 'runFinished')
			devEmit({ type: 'agent-run', phase: 'finished', runId: ev.run.id, status: ev.run.status, steps: ev.run.steps });
		if (ev.type === 'tool' && ev.tool.status !== 'running')
			devEmit({ type: 'agent-tool', name: ev.tool.name, status: ev.tool.status, path: ev.tool.path, added: ev.tool.added, removed: ev.tool.removed });
		if (applyEvent(turns, ev)) void scrollDown();
	}

	async function send(text: string) {
		const prompt = text.trim();
		if (!prompt || running) return;
		sending = true;
		const mine = ++sendSeq;
		stick = true;
		if (prompt === draft.trim()) draft = '';
		try {
			await agentSend(projectId, prompt, onEvent);
		} catch (e) {
			const err = e as Error;
			toasts.show(err.message, 'error');
			devEmit({ type: 'agent-run', phase: 'failed', error: err.message });
			if (!draft) draft = prompt;
		} finally {
			if (mine === sendSeq) sending = false;
		}
	}

	async function stop() {
		try {
			await agentCancel(projectId);
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function doContinue() {
		void send(await continuePrompt());
	}

	async function undo(run: RunRow) {
		if (undoing || running) return;
		undoing = run.id;
		try {
			const r = await undoRun(run.id);
			undone = [...undone, run.id];
			onUndone(r);
			toasts.show(r.changed.length ? `Undid the agent's changes to ${r.changed.length} file${r.changed.length === 1 ? '' : 's'}` : 'Nothing to undo');
			devEmit({ type: 'agent-undo', runId: run.id, changed: r.changed });
		} catch (e) {
			toasts.show(`Undo failed: ${(e as Error).message}`, 'error');
		} finally {
			undoing = null;
		}
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
			e.preventDefault();
			void send(draft);
		}
	}

	function copy(text: string) {
		void navigator.clipboard?.writeText(text).then(() => toasts.show('Copied'));
	}

	/** Keep links in replies from navigating the app window. */
	function blockLinks(e: MouseEvent) {
		const a = (e.target as HTMLElement).closest('a');
		if (a) e.preventDefault();
	}

	const ICONS: Record<string, Component> = {
		write_file: FilePlus,
		edit_file: Pencil,
		read_file: FileSearch,
		list_files: FolderTree,
		read_design_system: BookOpen
	};

	function toolIcon(t: ToolCallRow): Component {
		if (t.status === 'error') return TriangleAlert;
		if (t.status === 'running') return LoaderCircle;
		if (t.name === 'write_file' && !t.summary.startsWith('Created')) return FilePen;
		return ICONS[t.name] ?? FileSearch;
	}

	function time(ms: number) {
		return new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
	}

	function runSeconds(r: RunRow) {
		return r.endedAt ? formatDuration(r.endedAt - r.startedAt) : '';
	}

	const lastText = (t: Turn) => [...t.steps].reverse().find((s) => s.message.text.trim())?.message.text ?? '';
	const SUGGESTIONS = ['Add a testimonials section', 'Make it darker', 'Tighten mobile spacing'];
</script>

<section class="chat">
	<div class="chat-head">
		<strong class="truncate" title={title}>{title}</strong>
		<span class="spacer"></span>
		{#if model}
			<span class="mono xs subtle truncate model-name" title="Model for this project">{model.name}</span>
		{/if}
	</div>

	<div class="msgs" bind:this={msgsEl} onscroll={onScroll}>
		{#if loadError}
			<div class="callout danger small"><span class="icon-sm"><TriangleAlert /></span>{loadError}</div>
		{:else if loaded && !turns.length}
			<div class="empty">
				<p class="small subtle">
					Describe what to build or change. The agent reads and writes the project's files; every run is one step in
					the undo history.
				</p>
			</div>
		{/if}

		{#each turns as turn (turn.key)}
			{#if turn.user}
				<div class="msg-user">{turn.user.text}</div>
			{/if}
			{@const run = turn.run}
			<div class="msg-ai">
				<div class="who">
					<span class="role-chip">Agent</span>
					<span class="truncate">{run?.modelName ?? turn.steps[0]?.message.model ?? ''}</span>
					<span class="spacer"></span>
					{#if turn.user}<span>{time(turn.user.createdAt)}</span>{/if}
				</div>

				{#each turn.steps as step (step.message.id)}
					{#if step.message.reasoning}
						<details class="thought">
							<summary><span class="icon-sm"><Brain /></span>Thought<span class="icon-sm chev"><ChevronRight /></span></summary>
							<div class="thought-text">{step.message.reasoning}</div>
						</details>
					{/if}
					{@const shown = displayText(step.message.text)}
					{#if shown}
						<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
						<div class="md" role="presentation" onclick={blockLinks}>{@html renderMarkdown(shown)}</div>
					{/if}
					{#if step.tools.length}
						<div class="tools">
							{#each step.tools as t (t.id)}
								{@const Icon = toolIcon(t)}
								<div class="toolcall" class:run={t.status === 'running'} class:err={t.status === 'error'} title={t.status === 'error' ? t.summary : undefined}>
									<span class="icon-sm"><Icon /></span>
									<span class="verb truncate">{toolVerb(t, t.status === 'running')}</span>
									{#if t.path && t.status !== 'error'}
										<button class="file" onclick={() => onOpenFile(t.path!)} title="Open {t.path} in the code view">{t.path}</button>
									{/if}
									<span class="spacer"></span>
									{#if t.added}<span class="plus">+{t.added}</span>{/if}
									{#if t.removed}<span class="minus">−{t.removed}</span>{/if}
								</div>
							{/each}
						</div>
					{/if}
				{/each}

				{#if turn.live}
					{@const live = turn.live}
					{#if live.retry}
						<div class="callout warning small slim">
							<span class="icon-sm"><Clock /></span>
							<span>{live.retry.reason}. Retrying in {formatDuration(live.retry.delayMs)} (attempt {live.retry.attempt + 1}).</span>
						</div>
					{/if}
					{#if live.reasoning}
						<details class="thought" open={!live.text}>
							<summary>
								<span class="icon-sm"><Brain /></span>{live.text ? `Thought for ${formatDuration(live.reasoningMs)}` : 'Thinking…'}
								<span class="icon-sm chev"><ChevronRight /></span>
							</summary>
							<div class="thought-text">{live.reasoning}</div>
						</details>
					{/if}
					{@const shown = displayText(live.text)}
					{#if shown}
						<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
						<div class="md" role="presentation" onclick={blockLinks}>{@html renderMarkdown(shown)}</div>
					{/if}
					{#if live.pending.length}
						<div class="tools">
							{#each live.pending as p (p.index)}
								<div class="toolcall run">
									<span class="icon-sm"><LoaderCircle /></span>
									<span class="verb">{toolVerb({ name: p.name, status: 'running', summary: '' }, true)}</span>
									{#if p.path}<span class="file">{p.path}</span>{/if}
								</div>
							{/each}
						</div>
					{:else if !shown && !live.reasoning}
						<div class="typing" aria-label="Working"><span></span><span></span><span></span></div>
					{/if}
				{/if}

				{#if run && !turn.live && run.status !== 'running'}
					{#if run.status === 'error'}
						<div class="callout danger small slim">
							<span class="icon-sm"><TriangleAlert /></span>
							<div class="grow">
								<div>{run.error ?? 'The run failed.'}</div>
								{#if turn.user}
									<button class="btn sm retry" disabled={running} onclick={() => send(turn.user!.text)}><span class="icon-sm"><RotateCw /></span>Retry</button>
								{/if}
							</div>
						</div>
					{:else if run.status === 'limit'}
						<div class="callout warning small slim">
							<span class="icon-sm"><TriangleAlert /></span>
							<div class="grow">
								<div>
									Stopped at the {run.limitReason === 'tokens' ? 'token' : 'step'} limit ({run.limitReason === 'tokens'
										? `${formatTokens(run.promptTokens + run.completionTokens)} tokens`
										: `${run.steps} steps`}).
								</div>
								<button class="btn sm retry" disabled={running} onclick={doContinue}><span class="icon-sm"><Play /></span>Continue</button>
							</div>
						</div>
					{:else if run.status === 'cancelled'}
						<div class="xs subtle">Stopped.</div>
					{/if}
					<div class="run-foot">
						<span class="mono xs subtle">
							{formatTokens(run.promptTokens)} in · {formatTokens(run.completionTokens)} out{run.endedAt ? ` · ${runSeconds(run)}` : ''}
						</span>
						<span class="spacer"></span>
						{#if lastText(turn)}
							<button class="btn ghost icon sm" data-tip="Copy reply" aria-label="Copy reply" onclick={() => copy(displayText(lastText(turn)))}><Copy /></button>
						{/if}
						{#if run.revisionId}
							{#if undone.includes(run.id)}
								<span class="xs subtle">Undone</span>
							{:else}
								<button class="btn ghost sm" disabled={running || undoing === run.id} onclick={() => undo(run)} data-tip="Put back the files as they were before this run">
									<span class="icon-sm"><RotateCcw /></span>Undo
								</button>
							{/if}
						{/if}
					</div>
				{/if}
			</div>
		{/each}
	</div>

	<div class="chat-foot">
		{#if loaded && !model}
			<div class="callout warning small slim">
				<span class="icon-sm"><TriangleAlert /></span>
				<span>No model yet. <a href="/settings">Add a provider and choose a default model</a> to use the agent.</span>
			</div>
		{:else if loaded && !turns.length}
			<div class="suggest">
				{#each SUGGESTIONS as s (s)}
					<button class="chip sm" onclick={() => (draft = s)}>{s}</button>
				{/each}
			</div>
		{/if}
		<button class="btn ghost sm folder" onclick={onReveal}>
			<span class="icon-sm"><FolderOpen /></span><span class="mono xs truncate">{folder}</span>
		</button>
		<div class="composer">
			<textarea
				rows="2"
				bind:value={draft}
				onkeydown={onKeydown}
				placeholder={running ? 'The agent is working…' : 'Describe a change…'}
				aria-label="Message the agent"
				disabled={!model}
			></textarea>
			<div class="bar">
				<span class="xs subtle hint">{running ? '' : '↵ send · ⇧↵ new line'}</span>
				<span class="spacer"></span>
				{#if running}
					<button class="send stop" onclick={stop} aria-label="Stop" data-tip="Stop"><Square /></button>
				{:else}
					<button class="send" onclick={() => send(draft)} disabled={!draft.trim() || !model} aria-label="Send" data-tip="Send  ↵"><ArrowUp /></button>
				{/if}
			</div>
		</div>
	</div>
</section>

<style>
	.chat {
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--surface);
		border-right: 1px solid var(--border);
	}
	.chat-head {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 12px 8px 14px;
		border-bottom: 1px solid var(--border);
		height: 41px;
		min-width: 0;
	}
	.model-name {
		max-width: 50%;
	}
	.msgs {
		flex: 1;
		overflow: auto;
		padding: 14px;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.empty {
		padding: 8px 2px;
	}
	.msg-user {
		align-self: flex-end;
		max-width: 90%;
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-radius: 14px 14px 4px 14px;
		padding: 9px 12px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.msg-ai {
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--text-3);
		min-width: 0;
	}
	.role-chip {
		font-size: 11px;
		font-weight: 650;
		padding: 1px 7px;
		border-radius: 5px;
		background: var(--accent-soft);
		color: var(--accent);
		flex: none;
	}
	.thought summary {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: 12px;
		color: var(--text-3);
		cursor: pointer;
		list-style: none;
	}
	.thought summary::-webkit-details-marker {
		display: none;
	}
	.thought[open] .chev {
		transform: rotate(90deg);
	}
	.thought-text {
		margin-top: 6px;
		padding: 8px 10px;
		border-left: 2px solid var(--border-strong);
		font-size: 12px;
		color: var(--text-2);
		white-space: pre-wrap;
		max-height: 220px;
		overflow: auto;
	}
	.md {
		overflow-wrap: anywhere;
		line-height: 1.55;
	}
	.md :global(p) {
		margin: 0 0 8px;
	}
	.md :global(p:last-child),
	.md :global(ul:last-child),
	.md :global(ol:last-child) {
		margin-bottom: 0;
	}
	.md :global(ul),
	.md :global(ol) {
		margin: 0 0 8px;
		padding-left: 18px;
	}
	.md :global(code) {
		font-family: var(--font-mono);
		font-size: 0.88em;
		background: var(--surface-2);
		padding: 1px 4px;
		border-radius: 4px;
	}
	.md :global(pre) {
		background: var(--surface-2);
		padding: 8px 10px;
		border-radius: 8px;
		overflow: auto;
		font-size: 12px;
	}
	.md :global(pre code) {
		background: none;
		padding: 0;
	}
	.md :global(h1),
	.md :global(h2),
	.md :global(h3) {
		font-size: 14px;
		margin: 10px 0 6px;
	}
	.md :global(a) {
		color: var(--accent);
	}
	.tools {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.toolcall {
		display: flex;
		align-items: center;
		gap: 7px;
		padding: 5px 9px;
		border: 1px solid var(--border);
		border-radius: 8px;
		font-size: 12px;
		background: var(--surface);
		color: var(--text-2);
		min-width: 0;
	}
	.toolcall.err {
		color: var(--danger);
		border-color: color-mix(in srgb, var(--danger) 30%, var(--border));
	}
	.toolcall .verb {
		flex: none;
		max-width: 75%;
	}
	.toolcall .file {
		font-family: var(--font-mono);
		font-size: 11.5px;
		color: var(--text);
		background: none;
		border: 0;
		padding: 0;
		cursor: pointer;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}
	button.file:hover {
		text-decoration: underline;
	}
	.plus {
		color: var(--success);
		font-family: var(--font-mono);
		font-size: 11px;
	}
	.minus {
		color: var(--danger);
		font-family: var(--font-mono);
		font-size: 11px;
	}
	.toolcall.run > .icon-sm:first-child {
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	.typing {
		display: inline-flex;
		gap: 3px;
		padding: 6px 0;
	}
	.typing span {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--text-3);
		animation: blink 1.2s infinite;
	}
	.typing span:nth-child(2) {
		animation-delay: 0.2s;
	}
	.typing span:nth-child(3) {
		animation-delay: 0.4s;
	}
	@keyframes blink {
		0%,
		80%,
		100% {
			opacity: 0.25;
		}
		40% {
			opacity: 1;
		}
	}
	.slim {
		padding: 8px 10px;
		gap: 8px;
		align-items: flex-start;
		font-size: 12px;
	}
	.retry {
		margin-top: 6px;
	}
	.run-foot {
		display: flex;
		align-items: center;
		gap: 4px;
		min-height: 26px;
	}
	.chat-foot {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 0 10px 10px;
	}
	.suggest {
		display: flex;
		gap: 6px;
		overflow-x: auto;
		scrollbar-width: none;
	}
	.folder {
		justify-content: flex-start;
		max-width: 100%;
		color: var(--text-3);
	}
	.composer {
		border: 1px solid var(--border-strong);
		border-radius: 14px;
		background: var(--surface);
		box-shadow: var(--shadow-sm);
	}
	.composer:focus-within {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.composer textarea {
		width: 100%;
		border: 0;
		outline: none;
		resize: none;
		padding: 9px 12px 4px;
		background: transparent;
		min-height: 44px;
		max-height: 160px;
		line-height: 1.5;
		color: inherit;
		font: inherit;
	}
	.composer .bar {
		display: flex;
		align-items: center;
		gap: 4px;
		padding: 4px 8px 8px 12px;
	}
	.hint {
		white-space: nowrap;
	}
	.send {
		width: 28px;
		height: 28px;
		border-radius: 8px;
		border: 0;
		background: var(--text);
		color: var(--surface);
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.send:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.send.stop {
		background: var(--danger);
		color: #fff;
	}
	.send :global(svg) {
		width: 15px;
		height: 15px;
	}
</style>
