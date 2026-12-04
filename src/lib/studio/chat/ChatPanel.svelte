<script lang="ts">
	import {
		Activity,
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
		Eye,
		Image as ImageIcon,
		LoaderCircle,
		MessageSquare,
		MousePointer2,
		Paperclip,
		ArrowUpRight,
		X,
		Pencil,
		Play,
		RotateCcw,
		RotateCw,
		Square,
		Check,
		TriangleAlert,
		Clapperboard,
		Film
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
		type SendRequest,
		type ToolCallRow
	} from '#lib/ipc/agent.ts';
	import type { ProviderRow } from '#lib/ipc/bindings.ts';
	import type { Comment, CommentInput } from '#lib/ipc/comments.ts';
	import { listModels, listProviders } from '#lib/ipc/llm.ts';
	import { projectRoles, roleClass, roleName, routeMessage, type Pin, type ProjectRoles, type Routed } from '#lib/ipc/roles.ts';
	import ProjectRolesDialog from '#lib/roles/ProjectRolesDialog.svelte';
	import RoleMenu from '#lib/roles/RoleMenu.svelte';
	import { selectionRef, type SelectedElement } from '#lib/studio/canvas/label.ts';
	import type { HistoryChange, HistoryState } from '#lib/ipc/projects.ts';
	import { toasts } from '#lib/ui/toast.svelte.ts';
	import { chatContext, compactChat, undoCompaction, type CompactionRow, type ContextInfo } from '#lib/ipc/context.ts';
	import CompactionDivider from '#lib/studio/context/CompactionDivider.svelte';
	import ContextMeter from '#lib/studio/context/ContextMeter.svelte';
	import UsageDrawer from '#lib/studio/context/UsageDrawer.svelte';
	import { compactionRange, dividers, foldTurns, isFolded, unfoldTurns } from './context.ts';
	import { renderMarkdown } from './markdown.ts';
	import {
		applyEvent,
		buildTurns,
		displayText,
		formatDuration,
		formatTokens,
		groupSteps,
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
		/** Elements selected in the preview; attached to the next message. */
		selection?: SelectedElement[];
		onDeselect?: (id: string) => void;
		/** Every comment of the project (each turn lists the ones it addressed). */
		comments?: Comment[];
		/** Comments attached to the next message. */
		attachedComments?: Comment[];
		/** Take a comment off the next message (all of them without an id). */
		onDetachComment?: (id?: string) => void;
		/** What the preview knows about the comments' elements: styles, screenshots. */
		commentInputs?: (ids: string[]) => Promise<CommentInput[]>;
		/** A run started or ended: comment statuses changed. */
		onCommentsChanged?: () => void;
	}

	let {
		projectId,
		brief,
		folder,
		onReveal,
		onFiles,
		onHistory,
		onUndone,
		onOpenFile,
		selection = [],
		onDeselect,
		comments = [],
		attachedComments = [],
		onDetachComment,
		commentInputs,
		onCommentsChanged
	}: Props = $props();

	let composerEl: HTMLTextAreaElement | undefined = $state();

	/** Put the cursor in the composer (from the Inspector's "Ask the agent"). */
	export function focusComposer() {
		composerEl?.focus();
	}

	/** Start a message about something (Animate: "Ask the agent about this track"). */
	export function askAbout(text: string) {
		if (!draft.trim()) draft = text;
		else if (!draft.includes(text)) draft = `${text}\n${draft}`;
		composerEl?.focus();
	}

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
	let fileInput: HTMLInputElement | undefined = $state();
	let stick = true;

	// Model roles: the composer's menu and the live route preview.
	let roles = $state<ProjectRoles | null>(null);
	let models = $state<ModelRow[]>([]);
	let providers = $state<ProviderRow[]>([]);
	let routed = $state<Routed | null>(null);
	let pin = $state<Pin | null>(null);
	let keepPin = $state(false);
	/** Plan-then-apply for the next message; null follows the project/Settings. */
	let planPick = $state<boolean | null>(null);
	let showProjectRoles = $state(false);
	let images = $state<{ name: string; dataUrl: string }[]>([]);
	const planApply = $derived(planPick ?? roles?.planApply ?? roles?.routing.planApply ?? false);
	const MAX_IMAGES = 6;
	let sendSeq = 0;
	let loadedFor: string | null = null;

	// Context meter and compaction (CX-1…CX-6), and the chat's usage (TU-3).
	let ctxInfo = $state<ContextInfo | null>(null);
	let compactions = $state<CompactionRow[]>([]);
	/** A compaction in progress: the Utility model writing the summary. */
	let compacting = $state<{ model: string; auto: boolean } | null>(null);
	let undoingCompaction = $state(false);
	/** Bumped when the chat changes in ways the meter and usage drawer can't see. */
	let ctxVersion = $state(0);
	let usageOpen = $state(false);
	const dividerAfter = $derived(dividers(turns, compactions));

	const running = $derived(sending || turns.at(-1)?.run?.status === 'running');

	function devEmit(detail: Record<string, unknown>) {
		if (import.meta.env.DEV) window.dispatchEvent(new CustomEvent('kiln:studio', { detail }));
	}

	$effect(() => {
		const pid = projectId;
		if (pid !== loadedFor) {
			void load(pid);
			void loadRoles(pid);
		}
	});

	async function loadRoles(pid: string) {
		try {
			const [r, m, p] = await Promise.all([projectRoles(pid), listModels(), listProviders()]);
			if (pid !== projectId) return;
			roles = r;
			models = m;
			providers = p;
		} catch (e) {
			devEmit({ type: 'roles-error', error: (e as Error).message });
		}
	}

	// Where the next message goes, updated as you type (debounced).
	$effect(() => {
		const req = {
			text: draft,
			selected: selection.length,
			comments: attachedComments.length,
			motionComments: attachedComments.filter((c) => c.motion).length,
			images: images.length,
			pin: $state.snapshot(pin),
			escalated: false
		};
		const pid = projectId;
		void roles; // re-route when the project's roles change
		const t = setTimeout(() => {
			routeMessage(pid, req)
				.then((r) => {
					if (pid === projectId) routed = r;
				})
				.catch(() => {});
		}, 150);
		return () => clearTimeout(t);
	});

	// How full the next request is, as the message takes shape (debounced).
	$effect(() => {
		const req = {
			text: draft,
			selection: selection.map(selectionRef),
			images: images.length,
			pin: $state.snapshot(pin),
			escalated: false
		};
		const pid = projectId;
		void roles;
		void ctxVersion;
		const t = setTimeout(() => {
			chatContext(pid, req)
				.then((c) => {
					if (pid === projectId) ctxInfo = c;
				})
				.catch(() => {});
		}, 200);
		return () => clearTimeout(t);
	});

	async function compactNow() {
		if (compacting || running) return;
		compacting = { model: ctxInfo?.utilityModel ?? 'Utility', auto: false };
		stick = true;
		void scrollDown();
		try {
			const c = await compactChat(projectId);
			foldTurns(turns, c);
			compactions = [...compactions, c];
			toasts.show(`Context compacted · ${compactionRange(c)}`, 'success');
			devEmit({ type: 'compacted', auto: false, before: c.tokensBefore, after: c.tokensAfter });
		} catch (e) {
			toasts.show(`Couldn't compact: ${(e as Error).message}`, 'error');
		} finally {
			compacting = null;
			ctxVersion++;
		}
	}

	async function undoCompact(c: CompactionRow) {
		if (undoingCompaction || running) return;
		undoingCompaction = true;
		try {
			await undoCompaction(projectId, c.id);
			unfoldTurns(turns, c.id);
			compactions = compactions.filter((x) => x.id !== c.id);
			toasts.show('Full history restored');
			devEmit({ type: 'compaction-undone', id: c.id });
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		} finally {
			undoingCompaction = false;
			ctxVersion++;
		}
	}

	async function load(pid: string) {
		loadedFor = pid;
		loaded = false;
		loadError = null;
		try {
			const t = await chatTranscript(pid);
			if (loadedFor !== pid) return;
			turns = buildTurns(t);
			compactions = t.compactions;
			title = t.chat.title;
			model = t.model;
			loaded = true;
			stick = true;
			void scrollDown(true);
			const b = brief?.trim();
			if (b && !t.messages.length && t.model && !autoSent.has(pid)) {
				autoSent.add(pid);
				void send(b, { bare: true });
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
		if (ev.type === 'compacting') {
			compacting = { model: ev.model, auto: true };
			void scrollDown();
			devEmit({ type: 'compacting', percent: ev.percent });
			return;
		}
		if (ev.type === 'compacted') {
			compacting = null;
			if (ev.compaction) {
				foldTurns(turns, ev.compaction);
				compactions = [...compactions, ev.compaction];
				toasts.show(`Auto-compacted at ${ev.compaction.threshold ?? 85}% · ${compactionRange(ev.compaction)}`, 'success');
			} else if (ev.error) {
				toasts.show(`Auto-compaction failed: ${ev.error}`, 'error');
			}
			devEmit({ type: 'compacted', auto: true, before: ev.compaction?.tokensBefore, after: ev.compaction?.tokensAfter, error: ev.error });
			ctxVersion++;
			return;
		}
		if (ev.type === 'runFinished') {
			// The command still names the chat and revision; the run itself is over.
			sending = false;
			ctxVersion++;
			if (ev.history) onHistory(ev.history);
		}
		if (ev.type === 'named') {
			if (ev.chatTitle) title = ev.chatTitle;
			devEmit({ type: 'agent-named', chatTitle: ev.chatTitle, revisionLabel: ev.revisionLabel });
		}
		if (ev.type === 'runStarted' || ev.type === 'runFinished') onCommentsChanged?.();
		if (ev.type === 'runStarted') devEmit({ type: 'agent-run', phase: 'started', runId: ev.run.id });
		if (ev.type === 'runFinished')
			devEmit({ type: 'agent-run', phase: 'finished', runId: ev.run.id, status: ev.run.status, steps: ev.run.steps });
		if (ev.type === 'tool' && ev.tool.status !== 'running')
			devEmit({ type: 'agent-tool', name: ev.tool.name, status: ev.tool.status, path: ev.tool.path, added: ev.tool.added, removed: ev.tool.removed });
		if (applyEvent(turns, ev)) void scrollDown();
	}

	interface SendOpts {
		/** Just the text: no selection, images or menu choices (Continue, the brief). */
		bare?: boolean;
		escalatedFrom?: string;
		/** The answer to a run that stopped before changing manual edits. */
		manualEdits?: 'allow' | 'keep';
		/** Send these comments on their own (from the Comments tab or a pin). */
		commentIds?: string[];
	}

	/** Send comments to the agent now, without the composer's text. */
	export function sendComments(ids: string[]) {
		void send('', { commentIds: ids });
	}

	async function send(text: string, opts: SendOpts = {}) {
		const prompt = text.trim();
		const own = !!opts.commentIds;
		const commentIds = opts.commentIds ?? (opts.bare || opts.escalatedFrom ? [] : attachedComments.map((c) => c.id));
		if ((!prompt && !commentIds.length) || running || !model) return;
		sending = true;
		const mine = ++sendSeq;
		stick = true;
		const fromComposer = !own && prompt === draft.trim() && !opts.bare && !opts.escalatedFrom;
		let withComments: CommentInput[] = [];
		if (commentIds.length) {
			try {
				withComments = commentInputs ? await commentInputs(commentIds) : commentIds.map((id) => ({ id }));
			} catch {
				withComments = commentIds.map((id) => ({ id }));
			}
		}
		const request: SendRequest =
			opts.bare || opts.escalatedFrom
				? { prompt, escalatedFrom: opts.escalatedFrom ?? null, manualEdits: opts.manualEdits ?? null }
				: own
					? { prompt, comments: withComments }
					: {
							prompt,
							pin: $state.snapshot(pin),
							keepPin,
							planApply: planPick,
							selection: selection.map(selectionRef),
							images: $state.snapshot(images),
							comments: withComments
						};
		if (fromComposer && commentIds.length) onDetachComment?.();
		if (fromComposer) {
			draft = '';
			images = [];
			const kept = keepPin;
			pin = null;
			keepPin = false;
			planPick = null;
			if (kept) void loadRoles(projectId);
		}
		try {
			await agentSend(projectId, request, onEvent);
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
		void send(await continuePrompt(), { bare: true });
	}

	async function addFiles(files: Iterable<File>) {
		for (const f of files) {
			if (!f.type.startsWith('image/')) continue;
			if (images.length >= MAX_IMAGES) {
				toasts.show(`Attach at most ${MAX_IMAGES} images`, 'error');
				break;
			}
			if (f.size > 8 * 1024 * 1024) {
				toasts.show(`${f.name} is larger than 8 MB`, 'error');
				continue;
			}
			const dataUrl = await new Promise<string>((resolve, reject) => {
				const r = new FileReader();
				r.onload = () => resolve(String(r.result));
				r.onerror = () => reject(r.error);
				r.readAsDataURL(f);
			});
			images = [...images, { name: f.name || 'pasted image.png', dataUrl }];
		}
	}

	function onPaste(e: ClipboardEvent) {
		const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith('image/'));
		if (files.length) {
			e.preventDefault();
			void addFiles(files);
		}
	}

	function onDrop(e: DragEvent) {
		const files = [...(e.dataTransfer?.files ?? [])];
		if (files.some((f) => f.type.startsWith('image/'))) {
			e.preventDefault();
			void addFiles(files);
		}
	}

	/** "Selected: a | b", "Comments: #1, #2" and other notes saved on the user's message. */
	function notes(notice: string | null): { selected: string[]; comments: string | null; other: string[] } {
		const out = { selected: [] as string[], comments: null as string | null, other: [] as string[] };
		for (const line of (notice ?? '').split('\n').filter(Boolean)) {
			if (line.startsWith('Selected: ')) out.selected.push(...line.slice(10).split(' | '));
			else if (line.startsWith('Comments: ')) out.comments = line.slice(10);
			else out.other.push(line);
		}
		return out;
	}

	/** Comments a run was sent, with how they ended. */
	const commentsOf = (runId: string | undefined) => (runId ? comments.filter((c) => c.runId === runId).sort((a, b) => a.n - b.n) : []);
	const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;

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
		read_design_system: BookOpen,
		read_motion: Film,
		write_motion: Clapperboard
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

<section class="chat" data-tour="studio.chat">
	<div class="chat-head">
		<strong class="truncate" title={title}>{title}</strong>
		<span class="spacer"></span>
		{#if model}
			<span class="mono xs subtle truncate model-name" data-tip="This project's default model. The model menu by Send picks who answers each message.">{model.name}</span>
		{/if}
		<ContextMeter info={ctxInfo} compacting={!!compacting} disabled={running} oncompact={compactNow} />
		<button class="btn ghost icon sm" aria-label="Usage for this chat" data-tour="studio.usage" data-tip="Tokens, requests and cost for this chat" onclick={() => (usageOpen = true)}><Activity /></button>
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
				{@const n = notes(turn.user.notice)}
				<div class="msg-user" class:old={isFolded(turn)}>
					{#if n.selected.length || turn.user.attachments.length || n.other.length || n.comments}
						<div class="ctx">
							{#each n.other as o (o)}<span class="ctx-chip img"><span>{o}</span></span>{/each}
							{#if n.comments}{@const k = n.comments.split(', ').length}<span class="ctx-chip c"><MessageSquare size={11} /><span>{plural(k, 'comment')} · {n.comments}</span></span>{/if}
							{#each n.selected as l (l)}<span class="ctx-chip" title={l}><MousePointer2 size={11} /><span>{l.split(' · ')[0]}</span></span>{/each}
							{#each turn.user.attachments as a (a.file)}<span class="ctx-chip img" title={a.name}><ImageIcon size={11} /><span>{a.name}</span></span>{/each}
						</div>
					{/if}
					{turn.user.text}
				</div>
			{/if}
			{@const run = turn.run}
			{@const groups = groupSteps(turn.steps)}
			<div class="msg-ai" class:old={isFolded(turn)}>
				<div class="who">
					<span class="role-chip {roleClass(run?.role)}">{roleName(run?.role)}</span>
					<span class="truncate">{run?.modelName ?? turn.steps[0]?.message.model ?? ''}</span>
					{#if run?.routeReason}<span class="subtle truncate reason" title={run.routeReason}>· {run.routeReason === 'pinned' ? 'Chosen in the menu' : run.routeReason === 'model chosen in the menu' ? 'Chosen in the menu' : `Auto: ${run.routeReason}`}</span>{/if}
					<span class="spacer"></span>
					{#if turn.user}<span>{time(turn.user.createdAt)}</span>{/if}
				</div>

				{#each groups as g, gi (gi)}
				{#if g.role === 'vision'}
					<details class="substep vision-step">
						<summary>
							<span class="icon-sm"><Eye /></span><span class="role-chip vision">Vision</span><span class="mono xs">{g.model}</span>
							<span class="subtle">read {turn.user?.attachments.length ?? 0} image{turn.user?.attachments.length === 1 ? '' : 's'}</span>
							<span class="icon-sm chev"><ChevronRight /></span>
						</summary>
						<!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitised by DOMPurify -->
						<div class="md thought-text" role="presentation" onclick={blockLinks}>{@html renderMarkdown(g.steps.map((x) => x.message.text).join('\n\n'))}</div>
					</details>
				{:else}
				{#if groups.length > 1 || (run && g.role && g.role !== run.role)}
					<div class="substep-head">
						<span class="role-chip {roleClass(g.role)}">{roleName(g.role)}</span><span class="mono xs truncate">{g.model ?? ''}</span>
						{#if g.role === 'lead' && run?.role === 'editor'}<span class="subtle xs">plan</span>{/if}
					</div>
				{/if}
				{#each g.steps as step (step.message.id)}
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
				{/if}
				{/each}

				{#if turn.live}
					{@const live = turn.live}
					{#if live.phase && (live.phase.step !== 'act' || groups.length)}
						{@const ph = live.phase}
						{#if ph.role !== groups.at(-1)?.role || ph.model !== groups.at(-1)?.model}
							<div class="substep-head">
								<span class="role-chip {roleClass(ph.role)}">{roleName(ph.role)}</span><span class="mono xs truncate">{ph.model}</span>
								<span class="subtle xs">{ph.step === 'vision' ? 'reading images…' : ph.step === 'plan' ? 'planning…' : ''}</span>
							</div>
						{/if}
					{/if}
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
								<button class="btn sm retry" disabled={running} onclick={doContinue} data-tip="Carry on from where the run stopped, with fresh limits"><span class="icon-sm"><Play /></span>Continue</button>
							</div>
						</div>
					{:else if run.status === 'cancelled'}
						<div class="xs subtle">Stopped.</div>
					{/if}
					{@const sentComments = commentsOf(run.id)}
					{#if sentComments.length}
						<div class="resolved-list" data-testid="comment-results">
							{#each sentComments as c (c.id)}
								<div class="cres {c.status}">
									<span class="cnum xs {c.status}">{c.n}</span>
									<span class="grow">
										{c.body}
										{#if c.status === 'review' && c.note}<span class="xs note">Needs review: {c.note}</span>{/if}
										{#if c.status === 'orphaned'}<span class="xs note">Its element was removed.</span>{/if}
										{#if c.status === 'open'}<span class="xs note">Not done: the run stopped. It's open again.</span>{/if}
									</span>
									{#if c.status === 'resolved'}<span class="ok" aria-label="Resolved"><Check size={14} /></span>{:else if c.status === 'review'}<span class="warn" aria-label="Needs review"><TriangleAlert size={14} /></span>{/if}
								</div>
							{/each}
						</div>
					{/if}
					{#if run.overwrite.length}
						{@const list = run.overwrite.join(', ')}
						<div class="callout warning small slim escalate" data-testid="overwrite-ask">
							<span class="icon-sm"><TriangleAlert /></span>
							<div class="grow">
								<div><b>The agent wants to change your manual edits:</b> {list}.</div>
								{#if turn === turns[turns.length - 1]}
									<div class="row wrap">
										<button class="btn sm retry" disabled={running} onclick={() => send(`Go ahead: you may change my manual edits (${list}).`, { bare: true, manualEdits: 'allow' })} data-tip="The agent continues and may change them">
											Let it change them
										</button>
										<button class="btn sm retry" disabled={running} onclick={() => send(`Keep my manual edits (${list}) exactly as they are, and finish the request without changing them.`, { bare: true, manualEdits: 'keep' })} data-tip="The agent continues but can't change them">
											Keep my edits
										</button>
									</div>
								{/if}
							</div>
						</div>
					{/if}
					{#if run.escalation}
						<div class="callout warning small slim escalate">
							<span class="icon-sm"><TriangleAlert /></span>
							<div class="grow">
								<div><b>The Editor stopped:</b> {run.escalation}</div>
								{#if turn.user}
									<button class="btn sm retry" disabled={running} onclick={() => send(turn.user!.text, { escalatedFrom: run.id })} data-tip="Send the same request to the Design lead">
										<span class="icon-sm"><ArrowUpRight /></span>Escalate to Design lead
									</button>
								{/if}
							</div>
						</div>
					{/if}
					<div class="run-foot">
						<span class="mono xs subtle">
							{formatTokens(run.promptTokens)} in · {formatTokens(run.completionTokens)} out{run.endedAt ? ` · ${runSeconds(run)}` : ''}
						</span>
						<span class="spacer"></span>
						{#if lastText(turn)}
							<button class="btn ghost icon sm" data-tip="Copy the reply" aria-label="Copy reply" onclick={() => copy(displayText(lastText(turn)))}><Copy /></button>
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
			{@const div = dividerAfter.get(turn.key)}
			{#if div}
				<CompactionDivider
					compaction={div}
					latest={div.id === compactions.at(-1)?.id}
					undo={ctxInfo?.undo ?? null}
					busy={undoingCompaction || running}
					onundo={() => undoCompact(div)}
				/>
			{/if}
		{/each}
		{#if compacting}
			<div class="compacted live" aria-live="polite">
				<div class="row">
					<span class="icon-sm spin"><LoaderCircle /></span>
					<span>{compacting.auto ? 'Context is past the threshold. Compacting' : 'Compacting'} with <span class="role-chip">Utility</span> <span class="mono xs">{compacting.model}</span>…</span>
				</div>
			</div>
		{/if}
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
					<button class="chip sm" onclick={() => (draft = s)} data-tip="Use this suggestion">{s}</button>
				{/each}
			</div>
		{/if}
		<button class="btn ghost sm folder" onclick={onReveal} data-tip="Show the project folder in Finder">
			<span class="icon-sm"><FolderOpen /></span><span class="mono xs truncate">{folder}</span>
		</button>
		<div class="composer" role="group" aria-label="Message composer" data-tour="studio.composer" ondragover={(e) => e.preventDefault()} ondrop={onDrop}>
			{#if selection.length || images.length || attachedComments.length}
				<div class="composer-ctx">
					{#if attachedComments.length}
						<span class="ctx-chip c" data-testid="comment-chip">
							<MessageSquare size={11} /><span>{plural(attachedComments.length, 'comment')} · {attachedComments.map((c) => `#${c.n}`).join(', ')}</span>
							{#if onDetachComment}<button aria-label="Remove the comments" data-tip="Don't send these comments" onclick={() => onDetachComment()}><X size={11} /></button>{/if}
						</span>
					{/if}
					{#each selection as sel (sel.id)}
						<span class="ctx-chip" class:rt={!!sel.runtime} title={sel.runtime ? `${sel.label} — created by the page's script; the agent gets its selector and HTML` : sel.label}>
							<MousePointer2 size={11} /><span>{sel.label.split(' · ')[0]}</span>{#if sel.runtime}<span class="rt-tag">runtime</span>{/if}
							{#if onDeselect}<button aria-label="Remove {sel.label}" data-tip="Don't send this element" onclick={() => onDeselect(sel.id)}><X size={11} /></button>{/if}
						</span>
					{/each}
					{#each images as img, i (i)}
						<span class="ctx-chip img" title={img.name}>
							<img src={img.dataUrl} alt="" class="thumb" /><span>{img.name}</span>
							<button aria-label="Remove {img.name}" data-tip="Remove this image" onclick={() => (images = images.filter((_, j) => j !== i))}><X size={11} /></button>
						</span>
					{/each}
				</div>
			{/if}
			<textarea
				rows="2"
				bind:this={composerEl}
				bind:value={draft}
				onpaste={onPaste}
				onkeydown={onKeydown}
				placeholder={running ? 'The agent is working…' : attachedComments.length ? 'Add a note, or just send the comments…' : 'Describe a change…'}
				aria-label="Message the agent"
				disabled={!model}
			></textarea>
			<div class="bar">
				<button class="btn ghost icon sm" aria-label="Attach images" data-tip="Attach screenshots or images (you can also paste or drop them)" disabled={!model} onclick={() => fileInput?.click()}><Paperclip /></button>
				<input
					bind:this={fileInput}
					type="file"
					accept="image/png,image/jpeg,image/webp,image/gif"
					multiple
					hidden
					onchange={(e) => {
						const el = e.currentTarget as HTMLInputElement;
						void addFiles(el.files ?? []).then(() => (el.value = ''));
					}}
				/>
				<span class="xs subtle hint truncate">
					{#if routed?.vision && images.length}
						Vision · {routed.vision.name} reads the images first
					{:else if routed?.visionMissing && images.length}
						No model here can read images
					{:else if !running}
						↵ send · ⇧↵ new line
					{/if}
				</span>
				<span class="spacer"></span>
				<RoleMenu
					{routed}
					roles={roles?.roles ?? []}
					{models}
					{providers}
					{pin}
					chatPin={roles?.pin ?? null}
					{keepPin}
					{planApply}
					disabled={!model}
					onpin={(p) => (pin = p)}
					onkeep={(k) => (keepPin = k)}
					onplan={(on) => (planPick = on)}
					onproject={() => (showProjectRoles = true)}
				/>
				{#if running}
					<button class="send stop" onclick={stop} aria-label="Stop" data-tip="Stop the agent"><Square /></button>
				{:else}
					<button class="send" onclick={() => send(draft)} disabled={(!draft.trim() && !attachedComments.length) || !model} aria-label="Send" data-tip="Send  ↵"><ArrowUp /></button>
				{/if}
			</div>
		</div>
	</div>
</section>

<UsageDrawer open={usageOpen} {projectId} version={ctxVersion} onclose={() => (usageOpen = false)} />

<ProjectRolesDialog
	open={showProjectRoles}
	{projectId}
	{roles}
	{models}
	{providers}
	onchanged={() => void loadRoles(projectId)}
	onclose={() => (showProjectRoles = false)}
/>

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
	.reason {
		min-width: 0;
	}
	.resolved-list {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 8px 10px;
		border-radius: 8px;
		background: var(--surface-2);
		font-size: 12px;
	}
	.cres {
		display: flex;
		gap: 6px;
		align-items: flex-start;
	}
	.cres .grow {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.cres .note {
		color: var(--text-3);
	}
	.cres.review .note {
		color: var(--warning);
	}
	.cres .ok {
		color: var(--success);
		display: inline-flex;
	}
	.cres .warn {
		color: var(--warning);
		display: inline-flex;
	}
	.msg-user .ctx {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin-bottom: 6px;
	}
	.substep-head {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--text-3);
		padding-top: 2px;
		min-width: 0;
	}
	.substep summary {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--text-3);
		cursor: pointer;
		list-style: none;
	}
	.substep summary::-webkit-details-marker {
		display: none;
	}
	.substep[open] .chev {
		transform: rotate(90deg);
	}
	.composer-ctx {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		padding: 8px 10px 0;
	}
	.thumb {
		width: 14px;
		height: 14px;
		object-fit: cover;
		border-radius: 3px;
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
	.toolcall.run > .icon-sm:first-child,
	.spin {
		animation: spin 1s linear infinite;
	}
	.msg-user.old,
	.msg-ai.old {
		opacity: 0.42;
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
		min-width: 0;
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
