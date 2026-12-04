import type { Rect, RuntimeInfo } from '#lib/bridge/protocol.ts';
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

/**
 * Project-relative file from a preview URL path (`/p/<id>/a/b.html` → `a/b.html`).
 * Timeline-mode URLs (`/p/<id>/~t/a/b.html`, Animate) give the same file.
 */
export function fileFromPath(path: string, projectId: string): string | null {
	const prefix = `/p/${projectId}/`;
	if (!path.startsWith(prefix)) return null;
	let rel = decodeURIComponent(path.slice(prefix.length));
	if (rel === '~t' || rel.startsWith('~t/')) rel = rel.slice(3);
	return rel === '' || rel.endsWith('/') ? `${rel}index.html` : rel;
}

/** An element selected in the preview, as the composer attaches it. */
export interface SelectedElement {
	id: string;
	file: string;
	/** `h1.title · index.html:14` */
	label: string;
	/** Set when the page's script created it (no source line). */
	runtime?: RuntimeInfo;
}

/** What a message carries for a selected element. */
export function selectionRef(s: SelectedElement) {
	return {
		file: s.file,
		elementId: s.id,
		label: s.label,
		runtime: s.runtime ? { selector: s.runtime.selector, html: s.runtime.html, anchorId: s.runtime.anchorId } : null
	};
}
