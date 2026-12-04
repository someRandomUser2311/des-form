/**
 * The Studio's comments (requirements §6.5): the list, which are checked in
 * the Comments tab, which are attached to the next message, and the popover
 * that is open on the canvas.
 */

import { addComment, deleteComment, listComments, updateComment, type Comment, type NewComment } from '#lib/ipc/comments.ts';

export type CommentFilter = 'open' | 'sent' | 'resolved' | 'all';

/** A popover on the canvas: a new comment on elements, or an existing one. */
export type CommentPop =
	| { kind: 'new'; ids: string[]; quote: string | null }
	| { kind: 'existing'; id: string };

/** Statuses each filter shows. Needs review counts as open: it waits on the user. */
export function inFilter(c: Comment, f: CommentFilter): boolean {
	if (f === 'all') return true;
	if (f === 'open') return c.status === 'open' || c.status === 'review';
	if (f === 'sent') return c.status === 'sent';
	return c.status === 'resolved' || c.status === 'orphaned';
}

/** Comments drawn as pins: open, waiting on the agent or needing review, with an element on this page. */
export function pinned(list: Comment[], file: string): { n: number; id: string; elementId: string; status: Comment['status'] }[] {
	return list
		.filter((c) => c.file === file && (c.status === 'open' || c.status === 'sent' || c.status === 'review'))
		.flatMap((c) => {
			const el = c.targets.find((t) => t.elementId)?.elementId;
			return el ? [{ n: c.n, id: c.id, elementId: el, status: c.status }] : [];
		});
}

/** `5 min ago`, `just now`, `2 h ago`, or the date. */
export function ago(ms: number, now = Date.now()): string {
	const s = Math.max(0, Math.round((now - ms) / 1000));
	if (s < 45) return 'just now';
	const m = Math.round(s / 60);
	if (m < 60) return `${m} min ago`;
	const h = Math.round(m / 60);
	if (h < 24) return `${h} h ago`;
	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- formatted once, not state
	return new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

export class Comments {
	projectId = $state('');
	list = $state<Comment[]>([]);
	filter = $state<CommentFilter>('open');
	/** Checked in the Comments tab (ids). */
	checked = $state<string[]>([]);
	/** Attached to the next message (ids). */
	attached = $state<string[]>([]);
	pop = $state<CommentPop | null>(null);
	/** Send element screenshots with comments (models that read images). */
	shots = $state(true);
	error = $state<string | null>(null);

	open = $derived(this.list.filter((c) => c.status === 'open' || c.status === 'review'));
	shown = $derived(this.list.filter((c) => inFilter(c, this.filter)));

	byId(id: string): Comment | undefined {
		return this.list.find((c) => c.id === id);
	}

	async load(projectId: string) {
		this.projectId = projectId;
		try {
			const list = await listComments(projectId);
			if (projectId !== this.projectId) return;
			this.list = list;
			this.error = null;
			// Drop references to comments that went away or can't be sent any more.
			// eslint-disable-next-line svelte/prefer-svelte-reactivity -- local lookup
			const sendable = new Set(list.filter((c) => c.status === 'open' || c.status === 'review').map((c) => c.id));
			this.checked = this.checked.filter((id) => sendable.has(id));
			this.attached = this.attached.filter((id) => sendable.has(id));
		} catch (e) {
			this.error = (e as Error).message;
		}
	}

	async add(c: NewComment): Promise<Comment> {
		const added = await addComment(this.projectId, c);
		this.list = [...this.list, added];
		return added;
	}

	private replace(c: Comment) {
		this.list = this.list.map((x) => (x.id === c.id ? c : x));
	}

	async resolve(id: string) {
		this.replace(await updateComment(id, { status: 'resolved' }));
		this.checked = this.checked.filter((x) => x !== id);
		this.attached = this.attached.filter((x) => x !== id);
	}

	async reopen(id: string) {
		this.replace(await updateComment(id, { status: 'open' }));
	}

	async edit(id: string, body: string) {
		this.replace(await updateComment(id, { body }));
	}

	async remove(id: string) {
		await deleteComment(id);
		this.list = this.list.filter((c) => c.id !== id);
		this.checked = this.checked.filter((x) => x !== id);
		this.attached = this.attached.filter((x) => x !== id);
		if (this.pop?.kind === 'existing' && this.pop.id === id) this.pop = null;
	}

	toggleChecked(id: string) {
		this.checked = this.checked.includes(id) ? this.checked.filter((x) => x !== id) : [...this.checked, id];
	}

	/** The checked comments, or every open one when none is checked. */
	targets(): string[] {
		return this.checked.length ? [...this.checked] : this.open.map((c) => c.id);
	}

	attach(ids: string[]) {
		this.attached = [...this.attached, ...ids.filter((id) => !this.attached.includes(id))].filter((id) => {
			const c = this.byId(id);
			return c && (c.status === 'open' || c.status === 'review');
		});
	}

	detach(id?: string) {
		this.attached = id ? this.attached.filter((x) => x !== id) : [];
	}

	/** Comments attached to the next message, by number. */
	attachedComments(): Comment[] {
		return this.attached
			.map((id) => this.byId(id))
			.filter((c): c is Comment => !!c)
			.sort((a, b) => a.n - b.n);
	}
}
