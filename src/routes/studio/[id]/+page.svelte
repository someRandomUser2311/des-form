<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		ChevronDown,
		CircleHelp,
		CodeXml,
		Columns2,
		Download,
		Eye,
		Hand,
		History,
		House,
		LoaderCircle,
		MessageSquarePlus,
		Monitor,
		MousePointer2,
		PanelRight,
		Pencil,
		PenTool,
		Redo2,
		RotateCw,
		Smartphone,
		Tablet,
		TriangleAlert,
		Type,
		Undo2,
		Accessibility,
		WandSparkles,
		ChevronLeft,
		ChevronRight,
		PanelLeft,
		LibraryBig,
		X,
		Save
	} from '@lucide/svelte';
	import { Animate } from '#lib/animate/animate.svelte.ts';
	import MotionInspector from '#lib/animate/MotionInspector.svelte';
	import Timeline from '#lib/animate/Timeline.svelte';
	import { PRESETS, locate, selectorFor } from '#lib/animate/spec.ts';
	import { onDestroy, onMount, type Component } from 'svelte';
	import type { PreviewMode, SlideInfo } from '#lib/bridge/protocol.ts';
	import { saveDesignSystem, setProjectSkill } from '#lib/ipc/library.ts';
	import { previewApi } from '#lib/ipc/preview.ts';
	import { snapshot, type CommentInput, type Comment } from '#lib/ipc/comments.ts';
	import CommentPopover from '#lib/studio/comments/CommentPopover.svelte';
	import { Comments, pinned } from '#lib/studio/comments/comments.svelte.ts';
	import TimeCommentPop from '#lib/animate/TimeCommentPop.svelte';
	import type { CommentHooks } from '#lib/studio/comments/hooks.ts';
	import {
		closeProject,
		onHistoryChanged,
		onProjectChanged,
		openProject,
		projectFiles,
		readFile,
		redo as redoProject,
		revealProject,
		undo as undoProject,
		type HistoryChange,
		type OpenedProject,
		type ProjectInfo
	} from '#lib/ipc/projects.ts';
	import ExportModal from '#lib/projects/ExportModal.svelte';
	import type { ExportContext } from '#lib/projects/export.ts';
	import { help } from '#lib/tour/tour.svelte.ts';
	import RenameModal from '#lib/projects/RenameModal.svelte';
	import { projects } from '#lib/projects/store.svelte.ts';
	import Canvas from '#lib/studio/canvas/Canvas.svelte';
	import InspectorPanel from '#lib/studio/inspect/InspectorPanel.svelte';
	import { Inspection } from '#lib/studio/inspect/inspection.svelte.ts';
	import { elementAtLine } from '#lib/studio/inspect/tree.ts';
	import type { EditHooks } from '#lib/studio/edit/hooks.ts';
	import { parseTokens, type Token } from '#lib/studio/edit/tokens.ts';
	import type { ElementEdit } from '#lib/ipc/preview.ts';
	import ChatPanel from '#lib/studio/chat/ChatPanel.svelte';
	import CodeView from '#lib/studio/code/CodeView.svelte';
	import {
		DEFAULT_LAYOUT,
		onlyStyles,
		parseLayout,
		parseWidth,
		stepZoom,
		VIEWPORTS,
		viewportLabel,
		ZOOMS,
		zoomLabel,
		type StudioLayout
	} from '#lib/studio/viewport.ts';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PopMenu from '#lib/ui/PopMenu.svelte';
	import { toasts } from '#lib/ui/toast.svelte.ts';

	const LAYOUT_KEY = 'kiln.studio.layout';
	const VP_ICONS: Record<number, Component> = { 1280: Monitor, 768: Tablet, 390: Smartphone };

	const api = previewApi();
	const id = $derived(page.params.id ?? '');

	let opened = $state<OpenedProject | null>(null);
	/** Decks: the preview's slides, the one in view and whether the slide list shows. */
	let slides = $state<SlideInfo[]>([]);
	let slideCur = $state(-1);
	let slideRail = $state(true);
	let savingDs = $state(false);
	let loadError = $state<string | null>(null);
	let origin = $state('');
	let layout = $state<StudioLayout>({ ...DEFAULT_LAYOUT });
	let mode = $state<PreviewMode>('select');
	let scale = $state(1);
	let shownFile = $state('index.html');
	let codePath = $state('index.html');
	let canvasWidth = $state(0);
	let canvas: Canvas | undefined = $state();
	let chat: ChatPanel | undefined = $state();
	/** What's selected in the preview, shared by the canvas, Inspector, code view and composer. */
	const insp = new Inspection();
	const selection = $derived(insp.attachments());
	/** The project's design tokens (tokens.css), for the style panel. */
	let tokens = $state<Token[]>([]);
	/** Manual edits made in this visit. */
	let manualEdits = $state(0);
	/** Comments for the agent: pins, the Comments tab, the composer's chip. */
	const comments = new Comments();
	let savingComment = $state(false);
	let inspectorShow = $state<{ tab: 'inspect' | 'layers' | 'comments'; seq: number } | null>(null);
	let chatRunning = $state(false);
	let codeView: CodeView | undefined = $state();
	let busy = $state(false);
	let renaming = $state<ProjectInfo | null>(null);
	let exporting = $state<ProjectInfo | null>(null);
	let exportCtx = $state<ExportContext | null>(null);
	let zoomAnchor = $state<DOMRect | null>(null);
	let customWidth = $state('');
	let unlisten: (() => void)[] = [];
	let openedId: string | null = null;
	/** Design (edit the page) or Animate (the motion timeline, M11). */
	let studioMode = $state<'design' | 'animate'>('design');
	let anim = $state<Animate | null>(null);

	/** Debug builds: lets the projects self-test (/dev/selftest) follow what the Studio does. */
	function devEmit(detail: Record<string, unknown>) {
		if (import.meta.env.DEV) window.dispatchEvent(new CustomEvent('kiln:studio', { detail }));
	}

	const info = $derived(opened?.info);
	const history = $derived(opened?.history);
	const ds = $derived(opened?.designSystem ?? null);
	const animating = $derived(studioMode === 'animate' && !!anim);
	const showCanvas = $derived(layout.view !== 'code' || animating);
	const showCode = $derived(layout.view !== 'preview' && !animating);
	const showInspector = $derived(showCanvas && layout.inspector);

	/** The element selected in the preview, as Animate targets it. */
	const animSelection = $derived.by(() => {
		if (insp.selected.length !== 1) return null;
		const id = insp.selected[0];
		const p = insp.get(id);
		if (!p) return null;
		const selector = p.kind === 'source' ? selectorFor({ tag: p.el.tag, htmlId: p.el.htmlId, classes: p.el.classes }) : p.rt.selector;
		const children = insp.details?.id === id ? insp.details.childCount : 0;
		return { selector, label: insp.name(id), hasChildren: children > 1 };
	});

	function setStudioMode(m: 'design' | 'animate') {
		if (m === studioMode) return;
		studioMode = m;
		if (m === 'animate') {
			mode = 'select';
			comments.pop = null;
			void anim?.load();
			setTimeout(() => help.maybeStart('animate'), 400);
		} else anim?.pause();
		devEmit({ type: 'studioMode', mode: m });
	}

	/** Animate saved motion.json: the code view and file list follow; a newly linked page reloads. */
	function motionWritten(files: string[]) {
		void refreshFiles(files);
		void codeView?.diskChanged(files, false);
		if (files.some((f) => /\.html?$/i.test(f))) canvas?.reloadNow();
		devEmit({ type: 'motionWritten', files });
	}

	async function addAnimation() {
		if (!anim) return;
		const note = await anim.apply(PRESETS[0], animSelection);
		toasts.show(note ?? 'Select an element in the preview first');
	}

	/** The first selected element's lines, marked in the code view. */
	const codeHighlight = $derived.by(() => {
		const first = insp.selected.map((s) => insp.get(s)).find((p) => p?.kind === 'source');
		if (first?.kind !== 'source') return null;
		return { path: insp.file, from: first.el.line, to: first.el.endLine };
	});

	/** Clicking a line in the page's HTML selects the element written there. */
	function onLineClick(path: string, line: number) {
		if (!showCanvas || path !== insp.file) return;
		const el = elementAtLine(insp.tree, line);
		if (el) insp.select([el.id], { reveal: true });
	}

	function openCode(file: string) {
		codePath = file;
		if (layout.view === 'preview') setLayout({ view: 'split' });
	}

	async function loadTokens(pid: string) {
		try {
			tokens = parseTokens((await readFile(pid, 'tokens.css')).text);
		} catch {
			tokens = [];
		}
	}

	/** A manual edit of one element (style, link, image, delete, duplicate, move). */
	async function editElement(id: string, edit: ElementEdit) {
		if (!canvas) return null;
		await codeView?.settle();
		const out = await canvas.applyEdit(id, edit);
		if (out?.changed) {
			manualEdits++;
			refreshComments();
			toasts.show(out.label);
			devEmit({ type: 'manualEdit', label: out.label, files: out.files });
		}
		return out;
	}

	let commentTimer: ReturnType<typeof setTimeout> | undefined;
	/** Find the comments' elements again (after the page changed). */
	function refreshComments() {
		clearTimeout(commentTimer);
		const pid = opened?.info.project.id;
		if (!pid) return;
		commentTimer = setTimeout(() => void comments.load(pid), 120);
	}

	/** Open the popover for a new comment on these elements. */
	function startComment(ids: string[], quote: string | null = null) {
		const ok = ids.filter((i) => insp.get(i));
		if (!ok.length) return;
		if (insp.selected.join() !== ok.join()) insp.select(ok);
		comments.pop = { kind: 'new', ids: ok, quote };
	}

	async function saveComment(ids: string[], quote: string | null, body: string, addToChat: boolean) {
		if (savingComment) return;
		savingComment = true;
		try {
			const c = await comments.add({
				file: insp.file,
				body,
				quote,
				targets: ids.map((id) => {
					const p = insp.get(id);
					return p?.kind === 'runtime'
						? { elementId: id, label: insp.name(id), runtime: { selector: p.rt.selector, html: p.rt.html, anchorId: p.rt.anchorId } }
						: { elementId: id };
				})
			});
			comments.pop = null;
			if (addToChat) {
				comments.attach([c.id]);
				chat?.focusComposer();
			}
			toasts.show(`Comment #${c.n} added${addToChat ? ' to the chat' : ''}`);
			devEmit({ type: 'comment', n: c.n });
		} catch (e) {
			toasts.show(`Couldn't save the comment: ${(e as Error).message}`, 'error');
		} finally {
			savingComment = false;
		}
	}

	/** A comment from the list or a pin: select its element and show it. */
	function showComment(c: Comment, pop = true) {
		if (c.motion) {
			const m = c.motion;
			const go = () => {
				if (!anim || !locate(anim.spec, m.trackId)) return void toasts.show(`Comment #${c.n}'s animation track is gone`);
				anim.pause();
				anim.selectTrack(m.trackId);
				anim.seek(m.at);
				if (pop) timePop = { kind: 'existing', id: c.id, x: window.innerWidth / 2, y: window.innerHeight - 120 };
			};
			comments.pop = null;
			if (studioMode !== 'animate') {
				setStudioMode('animate');
				setTimeout(go, 400);
			} else go();
			return;
		}
		const el = c.targets.find((t) => t.elementId)?.elementId;
		if (c.file !== insp.file) {
			toasts.show(`Comment #${c.n} is on ${c.file}`);
			return;
		}
		if (!el || !insp.get(el)) {
			if (pop) comments.pop = { kind: 'existing', id: c.id };
			return;
		}
		insp.select([el], { reveal: true });
		if (pop) comments.pop = { kind: 'existing', id: c.id };
	}

	function sendComments(ids: string[]) {
		comments.pop = null;
		comments.checked = comments.checked.filter((id) => !ids.includes(id));
		comments.detach();
		chat?.sendComments(ids);
	}

	function attachComments(ids: string[]) {
		comments.attach(ids);
		comments.checked = [];
		comments.pop = null;
		chat?.focusComposer();
	}

	const SENT_STYLES = ['display', 'width', 'height', 'margin', 'padding', 'font-family', 'font-size', 'font-weight', 'line-height', 'color', 'background-color', 'border', 'border-radius'] as const;

	/** What the preview knows about each comment's element: key styles and a screenshot (CM-4). */
	async function commentInputs(ids: string[]): Promise<CommentInput[]> {
		const out: CommentInput[] = [];
		for (const id of ids) {
			const c = comments.byId(id);
			if (c?.motion) {
				const frames = comments.shots ? await framesAround(c.motion.at, c.motion.trackId) : [];
				out.push({ id, styles: [], crop: null, frames });
				continue;
			}
			const el = c?.file === insp.file ? c.targets.find((t) => t.elementId)?.elementId : undefined;
			const d = el && canvas ? await canvas.inspectNow(el) : null;
			const styles: [string, string][] = d ? SENT_STYLES.flatMap((k) => (d.styles[k] ? [[k, d.styles[k]!] as [string, string]] : [])) : [];
			let crop: string | null = null;
			if (d && el && comments.shots && canvas) {
				const rect = canvas.screenRect(el, d.rect);
				if (rect) crop = await snapshot(rect);
			}
			out.push({ id, styles, crop });
		}
		return out;
	}

	const commenting: CommentHooks = $derived({
		comments,
		running: chatRunning,
		onComment: (ids) => startComment(ids),
		onSelect: (c) => showComment(c),
		onAttach: attachComments,
		onSend: sendComments
	});

	/** The element the open popover points at. */
	const popAnchor = $derived.by(() => {
		const p = comments.pop;
		if (!p) return null;
		if (p.kind === 'new') return p.ids[0] ?? null;
		const c = comments.byId(p.id);
		return c?.file === insp.file ? (c.targets.find((t) => t.elementId)?.elementId ?? null) : null;
	});
	const pins = $derived(pinned(comments.list, insp.file));
	const nextNumber = $derived(Math.max(0, ...comments.list.map((c) => c.n)) + 1);

	// Comments pinned to a moment of a track (AN-15).
	type TimePop = { kind: 'new'; trackId: string; sceneId: string; selector: string; at: number; x: number; y: number } | { kind: 'existing'; id: string; x: number; y: number };
	let timePop = $state<TimePop | null>(null);
	const motionPins = $derived(
		comments.list.flatMap((c) =>
			c.motion && (c.status === 'open' || c.status === 'sent' || c.status === 'review') ? [{ id: c.id, n: c.n, trackId: c.motion.trackId, at: c.motion.at, status: c.status }] : []
		)
	);
	function pinAt(trackId: string, at: number, x: number, y: number) {
		const found = anim ? locate(anim.spec, trackId) : null;
		if (!found) return;
		timePop = { kind: 'new', trackId, sceneId: found.scene.id, selector: found.track.selector, at, x, y };
	}
	async function saveTimeComment(body: string) {
		const p = timePop;
		if (p?.kind !== 'new') return;
		try {
			const c = await comments.add({
				file: insp.file || info?.project.entry || 'index.html',
				targets: [],
				body,
				quote: null,
				motion: { sceneId: p.sceneId, trackId: p.trackId, at: p.at, selector: p.selector }
			});
			timePop = null;
			toasts.show(`Comment #${c.n} pinned at ${p.at.toFixed(2)}s`, 'success');
		} catch (e) {
			toasts.show(`Couldn't save the comment: ${(e as Error).message}`, 'error');
		}
	}
	/** Frames of the page just before, at and after a time-pinned comment's moment (AN-15). */
	async function framesAround(at: number, trackId: string): Promise<string[]> {
		if (!anim || !canvas || !animating) return [];
		const was = { time: anim.time, track: anim.trackId };
		anim.pause();
		anim.selectTrack(trackId);
		const out: string[] = [];
		for (const t of [Math.max(0, at - 0.1), at, Math.min(anim.length, at + 0.1)]) {
			anim.seek(t);
			await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 40))));
			const rect = canvas.motionRect();
			const shot = rect ? await snapshot(rect) : null;
			if (shot) out.push(shot);
		}
		anim.selectTrack(was.track);
		anim.seek(was.time);
		return out;
	}

	function editText(id: string) {
		if (!canvas?.editTextOf(id)) toasts.show('Only elements with plain text can be edited in place');
	}

	const editing: EditHooks = $derived({
		tokens,
		dsName: ds?.name ?? null,
		files: opened?.files ?? [],
		onLive: (selector, prop, value) => canvas?.liveStyle(selector, prop, value),
		onEdit: editElement,
		onEditText: editText,
		count: manualEdits,
		canUndo: !!history?.canUndo && !busy,
		onUndo: () => void undo()
	});

	/** The one selected element, when it has source. */
	function selectedSource(): string | null {
		if (insp.selected.length !== 1) return null;
		return insp.get(insp.selected[0])?.kind === 'source' ? insp.selected[0] : null;
	}

	/** Selection and edit keys, from the app or forwarded by the preview. */
	function selectionKey(key: string, shift: boolean, meta = false, alt = false): boolean {
		if (!showCanvas || (mode !== 'select' && !(mode === 'comment' && key === 'Escape'))) return false;
		const one = selectedSource();
		if (key === 'Escape' && insp.selected.length && !meta && !alt) insp.clear();
		else if (key === 'Enter' && insp.selected.length && !meta && !alt) insp.move(shift ? 'parent' : 'child');
		else if (key === 'Tab' && insp.selected.length && !meta && !alt) insp.move(shift ? 'prev' : 'next');
		else if ((key === 'Backspace' || key === 'Delete') && one && !meta && !alt) void editElement(one, { kind: 'delete' });
		else if (meta && !alt && key.toLowerCase() === 'd' && one) void editElement(one, { kind: 'duplicate' });
		else if (alt && !meta && (key === 'ArrowUp' || key === 'ArrowDown') && one) void editElement(one, { kind: 'move', up: key === 'ArrowUp' });
		else return false;
		return true;
	}

	function previewKey(k: { key: string; shift: boolean; meta: boolean; alt: boolean }) {
		if (k.key === 'Escape' && comments.pop) {
			comments.pop = null;
			return;
		}
		if (k.key === 'Escape' && mode === 'comment' && !insp.selected.length) {
			mode = 'select';
			return;
		}
		if (k.meta && k.key.toLowerCase() === 'z') {
			if (k.shift) void redo();
			else void undo();
			return;
		}
		selectionKey(k.key, k.shift, k.meta, k.alt);
	}

	function saveLayout() {
		try {
			localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
		} catch {
			/* storage unavailable */
		}
	}

	function setLayout(patch: Partial<StudioLayout>) {
		layout = { ...layout, ...patch };
		saveLayout();
	}

	onMount(() => {
		try {
			layout = parseLayout(localStorage.getItem(LAYOUT_KEY));
		} catch {
			/* storage unavailable */
		}
	});

	// (Re)open when the route's id changes.
	$effect(() => {
		const pid = id;
		if (pid && pid !== openedId) void load(pid);
	});

	async function load(pid: string) {
		if (openedId) void closeProject(openedId).catch(() => {});
		openedId = pid;
		opened = null;
		loadError = null;
		try {
			const [o, org] = await Promise.all([openProject(pid), origin ? Promise.resolve(origin) : api.origin()]);
			if (openedId !== pid) return;
			origin = org;
			opened = o;
			slides = [];
			slideCur = -1;
			shownFile = o.info.project.entry;
			const first = o.files.find((f) => f.path === o.info.project.entry) ?? o.files.find((f) => f.kind === 'html');
			codePath = first?.path ?? 'index.html';
			// From History's “Open in code view”.
			const asked = page.url.searchParams.get('file');
			if (asked && o.files.some((f) => f.path === asked)) openFile(asked);
			projects.upsert(o.info);
			manualEdits = 0;
			anim?.destroy();
			anim = new Animate(pid, { onWritten: motionWritten, onError: (m) => toasts.show(m, 'error') });
			if (studioMode === 'animate') void anim.load();
			comments.pop = null;
			comments.attached = [];
			comments.checked = [];
			void loadTokens(pid);
			void comments.load(pid);
			// First visit to the Studio (or asked for from Help): its tour, once the panes are up.
			setTimeout(() => openedId === pid && help.maybeStart('studio'), 700);
		} catch (e) {
			loadError = (e as Error).message;
		}
	}

	onMount(() => {
		void (async () => {
			unlisten.push(
				await onProjectChanged((pid, paths) => {
					if (pid === openedId) void diskChanged(paths, false);
				}),
				await onHistoryChanged((pid, h) => {
					if (pid === openedId && opened) opened.history = h;
				})
			);
		})();
	});

	onDestroy(() => {
		anim?.destroy();
		for (const u of unlisten) u();
		void codeView?.settle();
		if (openedId) void closeProject(openedId).catch(() => {});
	});

	async function refreshFiles(paths: string[]) {
		if (!opened) return;
		const known = new Set(opened.files.map((f) => f.path));
		if (paths.length && paths.every((p) => known.has(p))) return;
		try {
			opened.files = await projectFiles(opened.info.project.id);
		} catch {
			/* keep the old list */
		}
	}

	/** Files changed on disk: update the code view, then the preview. */
	async function diskChanged(paths: string[], force: boolean) {
		const started = performance.now();
		if (opened && (!paths.length || paths.includes('tokens.css'))) void loadTokens(opened.info.project.id);
		if (animating && (!paths.length || paths.includes('motion.json'))) void anim?.reloadFromDisk();
		if (!paths.length || paths.some((p) => /\.html?$/i.test(p))) refreshComments();
		void refreshFiles(paths);
		await codeView?.diskChanged(paths, force);
		let swapped = false;
		if (canvas && showCanvas) {
			if (onlyStyles(paths)) swapped = (await canvas.reloadStyles(paths)).swapped;
			else canvas.reloadNow();
		}
		const ms = Math.round(performance.now() - started);
		api.log(`disk change (${force ? 'undo/redo' : 'outside Kiln'}): ${paths.join(', ') || 'rescan'} · preview ${swapped ? 'hot-swapped' : 'reloaded'} in ${ms} ms`);
		devEmit({ type: 'disk', paths, force, swapped, ms });
	}

	/** A code-view save landed: refresh the preview as cheaply as possible. */
	async function onSaved(path: string, kind: string, startedAt: number) {
		if (!canvas || !showCanvas) return;
		if (kind === 'css') {
			const r = await canvas.reloadStyles([path]);
			const total = performance.now() - startedAt;
			api.log(
				`code view: ${path} saved and ${r.swapped ? `hot-swapped (bridge ${Math.round(r.ms)} ms)` : 'reloaded'} in ${Math.round(total)} ms after the 150 ms typing pause`
			);
			devEmit({ type: 'refreshed', path, swapped: r.swapped, ms: total });
		} else {
			canvas.reloadNow();
			devEmit({ type: 'refreshed', path, swapped: false, ms: performance.now() - startedAt });
		}
	}

	async function applyHistory(fn: (id: string) => Promise<HistoryChange>, verb: string) {
		if (!opened || busy) return;
		busy = true;
		try {
			await codeView?.settle();
			const before = verb === 'Undid' ? opened.history.undoLabel : opened.history.redoLabel;
			const r = await fn(opened.info.project.id);
			opened.history = r.history;
			if (r.changed.length) await diskChanged(r.changed, true);
			devEmit({ type: 'history', verb, changed: r.changed });
			toasts.show(`${verb}: ${before ?? 'last change'}`);
		} catch (e) {
			toasts.show(`${verb === 'Undid' ? 'Undo' : 'Redo'} failed: ${(e as Error).message}`, 'error');
		} finally {
			busy = false;
		}
	}

	const undo = () => applyHistory(undoProject, 'Undid');
	const redo = () => applyHistory(redoProject, 'Redid');

	function inTextField(t: EventTarget | null) {
		const el = t as HTMLElement | null;
		return !!el?.closest?.('input, textarea, select, [contenteditable], .cm-editor');
	}

	function goSlide(i: number) {
		if (!slides.length) return;
		const n = Math.max(0, Math.min(slides.length - 1, i));
		slideCur = n;
		canvas?.goSlide(n);
	}

	async function removeSkill() {
		if (!opened) return;
		try {
			await setProjectSkill(opened.info.project.id, null);
			opened.skill = null;
			opened.info.project.skillId = null;
			toasts.show('The agent no longer follows a skill in this project');
		} catch (e) {
			toasts.show((e as Error).message, 'error');
		}
	}

	async function saveDraft() {
		if (!opened || savingDs) return;
		savingDs = true;
		try {
			const ds = await saveDesignSystem(opened.info.project.id);
			await projects.reloadSystems();
			toasts.show(`Saved ${ds.name} to your design systems`, 'success');
		} catch (e) {
			toasts.show(`Couldn't save the design system: ${(e as Error).message}`, 'error');
		} finally {
			savingDs = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		const mod = e.metaKey || e.ctrlKey;
		if (mod && e.key.toLowerCase() === 'z' && !inTextField(e.target)) {
			e.preventDefault();
			if (e.shiftKey) void redo();
			else void undo();
			return;
		}
		// ⌘D and ⌥↑/↓ edit the selected element.
		if (!inTextField(e.target) && ((mod && !e.altKey && e.key.toLowerCase() === 'd') || (e.altKey && !mod && (e.key === 'ArrowUp' || e.key === 'ArrowDown')))) {
			if (selectionKey(e.key, e.shiftKey, mod, e.altKey)) {
				e.preventDefault();
				return;
			}
		}
		if (inTextField(e.target) || mod || e.altKey) {
			if (mod && (e.key === '=' || e.key === '+')) {
				e.preventDefault();
				setLayout({ zoom: stepZoom(scale, 1) });
			} else if (mod && e.key === '-') {
				e.preventDefault();
				setLayout({ zoom: stepZoom(scale, -1) });
			} else if (mod && e.key === '0') {
				e.preventDefault();
				setLayout({ zoom: 'fit' });
			}
			return;
		}
		// Escape closes an open comment popover first.
		if (e.key === 'Escape' && comments.pop) {
			e.preventDefault();
			comments.pop = null;
			return;
		}
		// Selection keys act on the preview unless a control has focus.
		const onControl = (e.target as HTMLElement | null)?.closest?.('button, a, [role="tab"], [role="treeitem"]');
		if (!onControl && ['Enter', 'Tab', 'Escape', 'Backspace', 'Delete'].includes(e.key) && selectionKey(e.key, e.shiftKey)) {
			e.preventDefault();
			return;
		}
		if (e.key === 'Escape' && comments.pop) {
			comments.pop = null;
			return;
		}
		if (e.key === 'Escape' && mode === 'comment' && !insp.selected.length) {
			mode = 'select';
			return;
		}
		if (e.key === 'Escape' && insp.selected.length && showCanvas) {
			insp.clear();
			return;
		}
		if (animating && ['c', 'C', 'h', 'H', 't', 'T', ' ', 'ArrowLeft', 'ArrowRight'].includes(e.key)) return;
		// Decks: ←/→ and Page Up/Down move between slides when nothing has focus.
		if (slides.length > 1 && showCanvas && !onControl && ['ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown'].includes(e.key)) {
			e.preventDefault();
			goSlide(slideCur + (e.key === 'ArrowLeft' || e.key === 'PageUp' ? -1 : 1));
			return;
		}
		if ((e.key === 'c' || e.key === 'C') && showCanvas) mode = 'comment';
		else if (e.key === 'v' || e.key === 'V') mode = 'select';
		else if ((e.key === 'i' || e.key === 'I') && showCanvas) setLayout({ inspector: !layout.inspector });
		else if ((e.key === 't' || e.key === 'T') && showCanvas && selectedSource()) editText(selectedSource()!);
		else if (e.key === 'h' || e.key === 'H') mode = 'interact';
	}

	function applyCustomWidth(e: Event) {
		e.preventDefault();
		const w = parseWidth(customWidth);
		if (w === null) {
			toasts.show('Enter a width between 240 and 3840 px', 'error');
			return;
		}
		setLayout({ viewport: w });
		zoomAnchor = null;
	}

	function openExport() {
		if (!info) return;
		const target = info;
		const sel = selectedSource();
		exportCtx = {
			width: layout.viewport === 'fill' ? Math.max(320, Math.round(canvasWidth)) : layout.viewport,
			height: 800,
			selection: sel,
			selectionLabel: sel ? insp.label(sel) : null,
			slides: slides.length,
			slide: slideCur
		};
		void (codeView?.settle() ?? Promise.resolve()).then(() => (exporting = target));
	}

	function openHistory() {
		void (codeView?.settle() ?? Promise.resolve()).then(() => goto(`/studio/${id}/history`));
	}

	function openFile(path: string) {
		codePath = path;
		if (layout.view === 'preview') setLayout({ view: 'split' });
	}

	function renamed(i: ProjectInfo) {
		if (opened) opened.info = i;
		projects.upsert(i);
	}
</script>

<svelte:window onkeydown={onKey} />

{#snippet commentPop(at: { left: number; top: number })}
	{@const pop = comments.pop}
	{#if pop?.kind === 'new'}
		{@const first = insp.get(pop.ids[0])}
		<CommentPopover
			left={at.left}
			top={at.top}
			next={{
				n: nextNumber,
				labels: pop.ids.map((i) => insp.name(i)),
				where: first?.kind === 'source' ? `${insp.file}:${first.el.line}${first.el.endLine > first.el.line ? `–${first.el.endLine}` : ''}` : null,
				runtime: first?.kind === 'runtime',
				quote: pop.quote
			}}
			busy={savingComment}
			onClose={() => (comments.pop = null)}
			onSave={(body, toChat) => void saveComment(pop.ids, pop.quote, body, toChat)}
		/>
	{:else if pop?.kind === 'existing'}
		{@const c = comments.byId(pop.id)}
		{#if c}
			<CommentPopover
				left={at.left}
				top={at.top}
				comment={c}
				busy={chatRunning}
				onClose={() => (comments.pop = null)}
				onResolve={() => void comments.resolve(c.id).then(() => (comments.pop = null), (e) => toasts.show(e.message, 'error'))}
				onReopen={() => void comments.reopen(c.id).catch((e) => toasts.show(e.message, 'error'))}
				onAttach={() => attachComments([c.id])}
				onSend={() => sendComments([c.id])}
				onDelete={() => void comments.remove(c.id).then(() => toasts.show(`Comment #${c.n} deleted`), (e) => toasts.show(e.message, 'error'))}
			/>
		{/if}
	{/if}
{/snippet}
<svelte:head><title>{info ? `${info.project.name} · Kiln` : 'Kiln'}</title></svelte:head>

{#if animating && timePop}
	{@const tp = timePop}
	{@const existing = tp.kind === 'existing' ? comments.byId(tp.id) : null}
	{#if tp.kind === 'new'}
		<TimeCommentPop
			pop={{ kind: 'new', n: nextNumber, selector: tp.selector, at: tp.at }}
			x={tp.x}
			y={tp.y}
			running={chatRunning}
			onSave={saveTimeComment}
			onResolve={() => {}}
			onAttach={() => {}}
			onSend={() => {}}
			onClose={() => (timePop = null)}
		/>
	{:else if existing}
		<TimeCommentPop
			pop={{ kind: 'existing', comment: existing }}
			x={tp.x}
			y={tp.y}
			running={chatRunning}
			onSave={async () => {}}
			onResolve={() => {
				const cid = existing.id;
				void comments.resolve(cid).then(() => (timePop = null), (e) => toasts.show(e.message, 'error'));
			}}
			onAttach={() => {
				const cid = existing.id;
				timePop = null;
				attachComments([cid]);
			}}
			onSend={() => {
				const cid = existing.id;
				timePop = null;
				sendComments([cid]);
			}}
			onClose={() => (timePop = null)}
		/>
	{/if}
{/if}

<div class="studio">
	<header class="topbar titlebar has-traffic" data-tauri-drag-region>
		<a class="btn ghost icon sm" href="/" data-tip="Back to Home" aria-label="Home"><House /></a>
		{#if info}
			<button class="proj-name" onclick={() => (renaming = info)} data-tip="Rename this project">
				<span class="truncate">{info.project.name}</span><span class="icon-sm subtle"><Pencil /></span>
			</button>
			{#if info.project.dsDraft}
				<span class="chip sm ds-chip" data-tip="The agent writes DESIGN.md and tokens.css here; save them to your design systems when you're happy"><LibraryBig class="icon-sm" />Design system draft</span>
			{:else if ds}
				<span class="chip sm ds-chip" data-tip="Design system the agent follows in this project"><span class="swatch" style:background={ds.swatches.accent}></span>{ds.name}</span>
			{/if}
			{#if opened?.skill}
				<span class="chip sm ds-chip skill-chip" data-tip="The agent follows this skill on every run in this project">
					<span class="truncate">Skill: {opened.skill.name}</span>
					<button class="chip-x" aria-label="Stop using {opened.skill.name}" onclick={removeSkill}><X /></button>
				</span>
			{/if}
		{/if}
		<span class="spacer"></span>
		<div class="center-tools">
			<div class="seg sm" role="radiogroup" aria-label="Studio mode" data-tour="studio.animate">
				<button class:on={studioMode === 'design'} role="radio" aria-checked={studioMode === 'design'} data-tip="Design: edit the page" onclick={() => setStudioMode('design')}>
					<span class="icon-sm"><PenTool /></span>Design
				</button>
				<button class:on={studioMode === 'animate'} role="radio" aria-checked={studioMode === 'animate'} data-tip="Animate: scenes, a timeline and easing for motion.json" onclick={() => setStudioMode('animate')}>
					<span class="icon-sm"><WandSparkles /></span>Animate
				</button>
			</div>
			{#if !animating}
			<div class="seg sm" role="radiogroup" aria-label="View" data-tour="studio.view">
				<button class:on={layout.view === 'preview'} role="radio" aria-checked={layout.view === 'preview'} data-tip="Only the live preview" onclick={() => setLayout({ view: 'preview' })}>
					<span class="icon-sm"><Eye /></span>Preview
				</button>
				<button class:on={layout.view === 'split'} role="radio" aria-checked={layout.view === 'split'} data-tip="Code and preview side by side" onclick={() => setLayout({ view: 'split' })}>
					<span class="icon-sm"><Columns2 /></span>Split
				</button>
				<button class:on={layout.view === 'code'} role="radio" aria-checked={layout.view === 'code'} data-tip="Only the code editor" onclick={() => setLayout({ view: 'code' })}>
					<span class="icon-sm"><CodeXml /></span>Code
				</button>
			</div>
			{/if}
			{#if showCanvas}
				<div class="seg sm" role="radiogroup" aria-label="Viewport" data-tour="studio.viewport">
					{#each VIEWPORTS as v (v.width)}
						{@const Icon = VP_ICONS[v.width]}
						<button
							class:on={layout.viewport === v.width}
							role="radio"
							aria-checked={layout.viewport === v.width}
							aria-label="{v.label} · {v.width}"
							data-tip="Preview at {v.label.toLowerCase()} width · {v.width}px"
							onclick={() => setLayout({ viewport: v.width })}
						>
							<span class="icon-sm"><Icon /></span>
						</button>
					{/each}
				</div>
			{/if}
		</div>
		<span class="spacer"></span>
		{#if animating && anim}
			<label class="rm-toggle" data-tip="Preview with prefers-reduced-motion: each track's fallback plays instead">
				<span class="switch"><input type="checkbox" bind:checked={anim.reduced} aria-label="Reduced motion" /><span></span></span>Reduced motion
			</label>
		{/if}
		<div class="hist" data-tour="studio.history">
			<button class="btn ghost icon sm" data-tip={history?.canUndo ? `Undo ${history.undoLabel ?? ''}  ⌘Z` : 'Nothing to undo'} aria-label="Undo" disabled={!history?.canUndo || busy} onclick={undo}><Undo2 /></button>
			<button class="btn ghost icon sm" data-tip={history?.canRedo ? `Redo ${history.redoLabel ?? ''}  ⇧⌘Z` : 'Nothing to redo'} aria-label="Redo" disabled={!history?.canRedo || busy} onclick={redo}><Redo2 /></button>
		</div>
		{#if showCanvas}
			<button
				class="btn ghost icon sm"
				class:active={layout.inspector}
				aria-label="Inspector"
				aria-pressed={layout.inspector}
				data-tip="{layout.inspector ? 'Hide' : 'Show'} the Inspector and Layers  I"
				data-tour="studio.inspector-toggle"
				onclick={() => setLayout({ inspector: !layout.inspector })}><PanelRight /></button
			>
		{/if}
		{#if info?.project.dsDraft}
			<button class="btn primary sm" onclick={saveDraft} disabled={savingDs} data-tip="Save DESIGN.md, tokens.css and assets/ as a design system"><span class="icon-sm"><Save /></span>Save to library</button>
		{/if}
		<button class="btn ghost sm" disabled={!info} onclick={openHistory} data-tip="Every revision: compare, restore, checkpoints · {history?.revisions ?? 0} revisions"><span class="icon-sm"><History /></span>History</button>
		<button class="btn sm" onclick={openExport} disabled={!info} data-tour="studio.export" data-tip="Save as HTML, ZIP, PDF or PNG"><span class="icon-sm"><Download /></span>Export</button>
		<button class="btn ghost icon sm" data-tour="studio.help" data-tip="Take the Studio tour" aria-label="Studio tour" onclick={() => help.start('studio')}><CircleHelp /></button>
	</header>

	{#if loadError}
		<div class="center">
			<EmptyState icon={TriangleAlert} title="Couldn't open this project">
				{loadError}
				{#snippet actions()}
					<button class="btn" onclick={() => goto('/projects')}>Back to projects</button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !opened || !origin}
		<div class="center subtle"><span class="spin"><LoaderCircle /></span>Opening…</div>
	{:else}
		{@const p = opened.info.project}
		<div class="body" class:split={layout.view === 'split' && !animating} class:code-only={layout.view === 'code' && !animating} class:with-insp={showInspector} class:animate={animating}>
			<ChatPanel
				bind:this={chat}
				projectId={p.id}
				brief={p.brief}
				folder={opened.info.folder}
				onReveal={() => revealProject(p.id).catch((e) => toasts.show(e.message, 'error'))}
				onFiles={(paths) => void diskChanged(paths, false)}
				onHistory={(h) => {
					if (opened) opened.history = h;
				}}
				onUndone={(r) => {
					if (opened) opened.history = r.history;
					if (r.changed.length) void diskChanged(r.changed, true);
				}}
				onOpenFile={openFile}
				selection={showCanvas ? selection : []}
				onDeselect={(id) => insp.select(insp.selected.filter((s) => s !== id))}
				comments={comments.list}
				attachedComments={comments.attachedComments()}
				onDetachComment={(cid) => comments.detach(cid)}
				{commentInputs}
				onCommentsChanged={() => void comments.load(p.id).then(() => (chatRunning = comments.list.some((c) => c.status === 'sent')))}
			/>

			{#if showCanvas}
				<section class="canvas-col">
					<div class="frame-bar">
						<button class="btn ghost icon sm" data-tip="Reload the preview" aria-label="Reload preview" onclick={() => canvas?.reloadNow()}><RotateCw /></button>
						<div class="url" data-tip="The page shown and the preview width">
							<span class="icon-sm"><CodeXml /></span>{shownFile}<span class="spacer"></span>
							<span class="mono xs subtle">{viewportLabel(layout.viewport, canvasWidth)}</span>
						</div>
						{#if slides.length && !animating}
							<div class="slide-nav" role="group" aria-label="Slides">
								<button class="btn ghost icon sm" class:active={slideRail} aria-pressed={slideRail} aria-label="Slide list" data-tip="{slideRail ? 'Hide' : 'Show'} the slide list" onclick={() => (slideRail = !slideRail)}><PanelLeft /></button>
								<button class="btn ghost icon sm" aria-label="Previous slide" data-tip="Previous slide  ←" disabled={slideCur <= 0} onclick={() => goSlide(slideCur - 1)}><ChevronLeft /></button>
								<span class="mono xs" data-testid="slide-count">{slideCur + 1} / {slides.length}</span>
								<button class="btn ghost icon sm" aria-label="Next slide" data-tip="Next slide  →" disabled={slideCur >= slides.length - 1} onclick={() => goSlide(slideCur + 1)}><ChevronRight /></button>
							</div>
						{/if}
						<span class="badge success" data-tip="The preview refreshes as soon as a file changes"><span class="dot success"></span>Live</span>
					</div>
					<div class="canvas-row">
					{#if slides.length && slideRail && !animating}
						<nav class="slide-rail" aria-label="Slide list">
							{#each slides as sl, i (i)}
								<button class="slide-item" class:on={i === slideCur} aria-current={i === slideCur ? 'true' : undefined} onclick={() => goSlide(i)}>
									<span class="slide-n">{i + 1}</span><span class="slide-title">{sl.title}</span>
								</button>
							{/each}
						</nav>
					{/if}
					<div class="canvas-host" bind:clientWidth={canvasWidth} data-tour="studio.canvas">
						<Canvas
							bind:this={canvas}
							{api}
							{origin}
							projectId={p.id}
							entry={p.entry}
							{mode}
							width={layout.viewport}
							zoom={layout.zoom}
							onScale={(s) => (scale = s)}
							onFile={(f) => (shownFile = f)}
							onEdited={(f) => codeView?.diskChanged([f], false)}
							onTextEdited={() => manualEdits++}
							inspection={insp}
							onKey={previewKey}
							{pins}
							onPin={(cid) => {
								const c = comments.byId(cid);
								if (c) showComment(c);
							}}
							onComment={(ids, quote) => startComment(ids, quote)}
							{popAnchor}
							popover={commentPop}
							motion={animating && anim ? { tracks: anim.playTracks, reduced: anim.reduced, reveal: anim.reveal } : null}
							motionTime={anim ? anim.time * 1000 : 0}
							motionFocus={animating && anim?.track ? { id: anim.track.id, label: `${anim.track.selector}${anim.held ? (anim.held.state.kind === "class" ? `.${anim.held.state.cls}` : `:${anim.held.state.kind}`) : ""} · ${anim.track.id}` } : null}
							forced={animating && anim?.held ? { selector: anim.held.selector, state: anim.held.state.kind === 'class' ? null : anim.held.state.kind, cls: anim.held.state.kind === 'class' ? anim.held.state.cls : null } : null}
							onMotionLoaded={(counts) => {
								if (anim) anim.counts = { ...anim.counts, ...counts };
							}}
							onMotionPicked={(tracks) => {
								if (anim) anim.trackId = tracks[0] ?? null;
							}}
							onSlides={(list, current) => {
								slides = list;
								slideCur = current;
							}}
							onEvent={(line, level) => {
								if (level === 'error') toasts.show(line, 'error');
								api.log(line);
								devEmit({ type: 'event', line, level: level ?? 'info' });
							}}
						/>
					</div>
					</div>
					{#if animating && anim}
						{#if anim.reduced}
							<div class="mode-banner rm" role="status"><span class="icon-sm"><Accessibility /></span>Previewing reduced motion · each track plays its fallback</div>
						{/if}
						<Timeline
							{anim}
							selector={animSelection?.selector ?? null}
							onAdd={() => void addAnimation()}
							onInfo={(m) => toasts.show(m)}
							pins={motionPins}
							onPinAt={pinAt}
							onOpenPin={(cid, x, y) => (timePop = { kind: 'existing', id: cid, x, y })}
						/>
					{/if}
					{#if mode === 'comment'}
						<div class="mode-banner" role="status">
							<span class="icon-sm"><MessageSquarePlus /></span>Comment mode · click an element, or select some of its text, to leave a note for the agent
							<button class="btn sm" onclick={() => (mode = 'select')}>Done</button>
						</div>
					{/if}
					<div class="tool-dock" class:hidden={animating} data-tour="studio.tools">
						<button class:on={mode === 'select'} data-tip="Select: hover to inspect, click to pick elements for the chat  V" aria-label="Select" onclick={() => (mode = 'select')}><MousePointer2 /></button>
						<button class:on={mode === 'interact'} data-tip="Interact: use the page like a visitor  H" aria-label="Interact" onclick={() => (mode = 'interact')}><Hand /></button>
						<button class:on={mode === 'comment'} data-tip="Comment: click an element to leave a note for the agent  C" aria-label="Comment" onclick={() => (mode = 'comment')}><MessageSquarePlus /></button>
						<button disabled data-tip="Double-click text in Select mode to edit it" aria-label="Edit text"><Type /></button>
						<div class="vdivider"></div>
						<button
							class="zoom"
							data-tip="Zoom and page width  ⌘0"
							data-tip-side="top"
							aria-haspopup="menu"
							aria-expanded={!!zoomAnchor}
							onclick={(e) => (zoomAnchor = zoomAnchor ? null : e.currentTarget.getBoundingClientRect())}
						>
							{zoomLabel(layout.zoom, scale)}<span class="icon-sm"><ChevronDown /></span>
						</button>
					</div>
				</section>
			{/if}

			{#if showInspector && animating && anim}
				<MotionInspector
					{anim}
					selection={animSelection}
					onAsk={(t) => chat?.askAbout(`About the ${t.selector} animation (${t.id}): `)}
					onInfo={(m, kind) => toasts.show(m, kind === 'error' ? 'error' : 'info')}
					onClose={() => setLayout({ inspector: false })}
				/>
			{:else if showInspector}
				<InspectorPanel
					{insp}
					{api}
					projectId={p.id}
					onOpenCode={openCode}
					onAsk={() => chat?.focusComposer()}
					onClose={() => setLayout({ inspector: false })}
					{editing}
					{commenting}
					show={inspectorShow}
				/>
			{/if}

			{#if showCode}
				<section class="code-col">
					<CodeView
						bind:this={codeView}
						projectId={p.id}
						files={opened.files}
						path={codePath}
						onPath={(path) => (codePath = path)}
						{onSaved}
						onError={(m) => toasts.show(m, 'error')}
						highlight={showCanvas ? codeHighlight : null}
						{onLineClick}
					/>
				</section>
			{/if}

		</div>
	{/if}
</div>

<PopMenu anchor={zoomAnchor} width={220} onclose={() => (zoomAnchor = null)}>
	<div class="menu-label">Zoom</div>
	<button role="menuitemradio" aria-checked={layout.zoom === 'fit'} onclick={() => setLayout({ zoom: 'fit' })}>
		Fit to window<span class="spacer"></span><span class="kbd">⌘0</span>
	</button>
	{#each ZOOMS as z (z)}
		<button role="menuitemradio" aria-checked={layout.zoom === z} onclick={() => setLayout({ zoom: z })}>
			{Math.round(z * 100)}%{#if z === 1}<span class="spacer"></span><span class="xs subtle">actual size</span>{/if}
		</button>
	{/each}
	<div class="sep"></div>
	<div class="menu-label">Page width</div>
	<button role="menuitemradio" aria-checked={layout.viewport === 'fill'} onclick={() => setLayout({ viewport: 'fill' })}>Fill the canvas</button>
	<form class="cw" onsubmit={applyCustomWidth}>
		<input class="input sm" bind:value={customWidth} placeholder="Custom, e.g. 1440" aria-label="Custom width in px" inputmode="numeric" />
		<button class="btn sm" type="submit">Set</button>
	</form>
</PopMenu>

<RenameModal target={renaming} onclose={() => (renaming = null)} ondone={renamed} />
<ExportModal target={exporting} context={exportCtx} onclose={() => (exporting = null)} />

<style>
	.studio {
		height: 100vh;
		display: grid;
		grid-template-rows: 46px 1fr;
		background: var(--canvas);
	}
	.hist {
		display: flex;
		gap: 2px;
	}
	.topbar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding-right: 10px;
		background: var(--surface);
		border-bottom: 1px solid var(--border);
		position: relative;
		height: 46px;
	}
	.proj-name {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-weight: 600;
		padding: 4px 8px;
		border-radius: 6px;
		border: 0;
		background: none;
		cursor: pointer;
		color: var(--text);
		max-width: 260px;
	}
	.proj-name:hover {
		background: var(--surface-2);
	}
	.ds-chip .swatch {
		width: 12px;
		height: 12px;
		border-radius: 3px;
	}
	/* In the bar's flow between two spacers (not absolutely centred), so long names and chips never sit under it. */
	.center-tools {
		flex: none;
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.center {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-height: 0;
	}
	.spin {
		display: grid;
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	.body {
		display: grid;
		grid-template-columns: 340px minmax(0, 1fr);
		min-height: 0;
	}
	.body.split {
		grid-template-columns: 340px minmax(0, 1fr) minmax(0, 1fr);
	}
	.body.with-insp {
		grid-template-columns: 340px minmax(0, 1fr) 280px;
	}
	.body.animate.with-insp {
		grid-template-columns: 340px minmax(0, 1fr) 300px;
	}
	.body.animate .canvas-host {
		padding-bottom: 0;
	}
	.mode-banner.rm {
		background: var(--text);
		color: var(--surface);
		padding: 5px 12px;
	}
	.rm-toggle {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		height: 26px;
		padding: 0 8px;
		border-radius: 7px;
		font-size: 12px;
		color: var(--text-2);
		cursor: pointer;
		white-space: nowrap;
	}
	.rm-toggle:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.body.split.with-insp {
		grid-template-columns: 340px minmax(0, 1fr) 280px minmax(0, 1fr);
	}
	.canvas-col {
		position: relative;
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--canvas);
	}
	.frame-bar {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 10px 16px 0;
		color: var(--text-3);
		font-size: 12px;
	}
	.url {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 6px;
		height: 26px;
		padding: 0 10px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 7px;
		color: var(--text-2);
		min-width: 0;
		font-family: var(--font-mono);
	}
	.canvas-row {
		flex: 1;
		min-height: 0;
		display: flex;
	}
	.canvas-host {
		flex: 1;
		min-width: 0;
		min-height: 0;
		display: flex;
		padding-bottom: 56px;
	}
	.slide-nav {
		display: flex;
		align-items: center;
		gap: 2px;
		color: var(--text-2);
	}
	.slide-nav .mono {
		min-width: 44px;
		text-align: center;
	}
	.slide-rail {
		width: 168px;
		flex: none;
		overflow: auto;
		padding: 12px 0 64px 12px;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.slide-item {
		display: flex;
		gap: 8px;
		align-items: flex-start;
		text-align: left;
		padding: 8px 10px;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--surface);
		color: var(--text-2);
		font: 12px/1.35 var(--font);
		cursor: pointer;
		aspect-ratio: 16 / 9;
	}
	.slide-item:hover {
		border-color: var(--border-strong);
		color: var(--text);
	}
	.slide-item.on {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent-soft);
		color: var(--text);
	}
	.slide-n {
		font: 600 10.5px var(--font-mono);
		color: var(--text-3);
		flex: none;
	}
	.slide-title {
		display: -webkit-box;
		line-clamp: 4;
		-webkit-line-clamp: 4;
		-webkit-box-orient: vertical;
		overflow: hidden;
		font-weight: 550;
	}
	.skill-chip {
		gap: 4px;
	}
	.chip-x {
		display: inline-grid;
		place-items: center;
		width: 16px;
		height: 16px;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		opacity: 0.6;
		cursor: pointer;
	}
	.chip-x:hover {
		opacity: 1;
	}
	.chip-x :global(svg) {
		width: 12px;
		height: 12px;
	}
	.mode-banner {
		position: absolute;
		top: 52px;
		left: 50%;
		transform: translateX(-50%);
		z-index: 9;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 5px 6px 5px 12px;
		border-radius: 999px;
		background: var(--comment);
		color: #fff;
		font-size: 12px;
		box-shadow: var(--shadow-md);
		white-space: nowrap;
	}
	.mode-banner .btn {
		height: 24px;
		border-radius: 999px;
	}
	.tool-dock {
		position: absolute;
		bottom: 12px;
		left: 50%;
		transform: translateX(-50%);
		display: flex;
		align-items: center;
		gap: 2px;
		padding: 4px;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: 12px;
		box-shadow: var(--shadow-lg);
		z-index: 10;
	}
	.tool-dock button {
		width: 32px;
		height: 32px;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-2);
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.tool-dock button:hover:not(:disabled) {
		background: var(--surface-2);
		color: var(--text);
	}
	.tool-dock button:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.tool-dock button.on {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.tool-dock :global(svg) {
		width: 16px;
		height: 16px;
	}
	.tool-dock .zoom {
		display: inline-flex;
		width: auto;
		gap: 4px;
		padding: 0 8px;
		font-size: 12px;
		white-space: nowrap;
	}
	.tool-dock .zoom :global(svg) {
		width: 12px;
		height: 12px;
	}
	.vdivider {
		width: 1px;
		align-self: stretch;
		margin: 6px 4px;
		background: var(--border);
	}
	.code-col {
		min-width: 0;
		min-height: 0;
		border-left: 1px solid var(--border);
	}
	.cw {
		display: flex;
		gap: 6px;
		padding: 4px 8px 6px;
	}
	.cw .input {
		flex: 1;
		min-width: 0;
	}
</style>
