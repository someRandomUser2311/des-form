import type { Rect } from '#lib/bridge/protocol.ts';
import type { ElementInfo } from '#lib/ipc/preview.ts';

/** `h1.title 320×48 · index.html:14` — what the hover label shows. */
export function elementLabel(el: Pick<ElementInfo, 'tag' | 'htmlId' | 'classes' | 'line'>, rect: Rect | null, file: string): string {
	const id = el.htmlId ? `#${el.htmlId}` : '';
	const classes = el.classes
		.slice(0, 2)
		.map((c) => `.${c}`)
		.join('');
	const size = rect ? ` ${Math.round(rect.w)}×${Math.round(rect.h)}` : '';
	return `${el.tag}${id}${classes}${size} · ${file}:${el.line}`;
}

/** Project-relative file from a preview URL path (`/p/<id>/a/b.html` → `a/b.html`). */
export function fileFromPath(path: string, projectId: string): string | null {
	const prefix = `/p/${projectId}/`;
	if (!path.startsWith(prefix)) return null;
	const rel = decodeURIComponent(path.slice(prefix.length));
	return rel === '' || rel.endsWith('/') ? `${rel}index.html` : rel;
}

/** An element selected in the preview, as the composer attaches it. */
export interface SelectedElement {
	id: string;
	file: string;
	/** `h1.title · index.html:14` */
	label: string;
}
