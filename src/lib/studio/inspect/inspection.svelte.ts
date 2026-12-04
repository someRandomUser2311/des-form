/**
 * What's selected in the preview, shared by the canvas, the Inspector, Layers,
 * the code view and the composer. The canvas fills in the page's element map,
 * runtime elements and computed styles; everyone else reads and selects.
 */

import type { InspectProp, Rect, RuntimeInfo } from '#lib/bridge/protocol.ts';
import type { ElementInfo, FileMap } from '#lib/ipc/preview.ts';
import type { SelectedElement } from '#lib/studio/canvas/label.ts';
import { buildTree, chainOf, navigate, shortName, type Direction, type Tree } from './tree.ts';

/** The bridge's answer to `inspect`. */
export interface Inspected {
	id: string;
	rect: Rect;
	styles: Partial<Record<InspectProp, string>>;
	text: string;
	childCount: number;
}

export type Picked = { kind: 'source'; id: string; el: ElementInfo } | { kind: 'runtime'; id: string; rt: RuntimeInfo };

export class Inspection {
	/** Page shown in the preview, relative to the project. */
	file = $state('');
	map = $state<FileMap | null>(null);
	selected = $state<string[]>([]);
	/** Runtime elements seen this session, by bridge id. */
	runtime = $state<Record<string, RuntimeInfo>>({});
	/** Outline requested from outside the preview (hovering a Layers row). */
	highlight = $state<string | null>(null);
	/** Bumped to ask the canvas to scroll the first selected element into view. */
	revealSeq = $state(0);
	/** Computed details of the single selected element. */
	details = $state<Inspected | null>(null);

	tree: Tree = $derived(buildTree(this.map?.elements ?? []));

	/** A new page or a fresh element map: drop what no longer exists. */
	setMap(file: string, map: FileMap | null) {
		const sameFile = file === this.file;
		this.file = file;
		this.map = map;
		if (!sameFile) {
			this.runtime = {};
			this.selected = [];
		} else {
			this.selected = this.selected.filter((id) => this.get(id));
		}
		if (this.details && !this.selected.includes(this.details.id)) this.details = null;
	}

	get(id: string): Picked | null {
		if (id.startsWith('r')) {
			const rt = this.runtime[id];
			return rt ? { kind: 'runtime', id, rt } : null;
		}
		const el = this.tree.byId.get(id);
		return el ? { kind: 'source', id, el } : null;
	}

	name(id: string): string {
		const p = this.get(id);
		if (!p) return id;
		return p.kind === 'source' ? shortName(p.el) : shortName({ tag: p.rt.tag, classes: p.rt.classes });
	}

	/** `h1.title · index.html:14`, or `div.toast · runtime`. */
	label(id: string): string {
		const p = this.get(id);
		if (!p) return id;
		return p.kind === 'source' ? `${this.name(id)} · ${this.file}:${p.el.line}` : `${this.name(id)} · runtime`;
	}

	chain(id: string): string[] {
		return chainOf(this.tree, this.runtime, id);
	}

	addRuntime(id: string, rt: RuntimeInfo) {
		const old = this.runtime[id];
		// Hover reports come without the HTML snapshot; keep the one from the click.
		if (!old || rt.html || !old.html) this.runtime = { ...this.runtime, [id]: rt.html || !old ? rt : { ...rt, html: old.html } };
	}

	select(ids: string[], opts: { reveal?: boolean } = {}) {
		this.selected = ids.filter((id, i) => ids.indexOf(id) === i && this.get(id));
		if (opts.reveal && this.selected.length) this.revealSeq++;
	}

	toggle(id: string) {
		this.select(this.selected.includes(id) ? this.selected.filter((s) => s !== id) : [...this.selected, id]);
	}

	clear() {
		this.selected = [];
	}

	/** Parent, first child or sibling of the (first) selected element. */
	move(dir: Direction): boolean {
		const cur = this.selected[0];
		if (!cur) return false;
		const next = navigate(this.tree, this.runtime, cur, dir);
		if (!next) return false;
		this.select([next], { reveal: true });
		return true;
	}

	/** What the composer attaches. */
	attachments(): SelectedElement[] {
		return this.selected.map((id) => {
			const p = this.get(id);
			return { id, file: this.file, label: this.label(id), runtime: p?.kind === 'runtime' ? p.rt : undefined };
		});
	}
}
