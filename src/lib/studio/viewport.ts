/** Viewport presets, zoom steps and the Studio's remembered layout. */

export type StudioView = 'preview' | 'split' | 'code';
export type Viewport = number | 'fill';
export type Zoom = number | 'fit';

export const VIEWPORTS: { width: number; label: string }[] = [
	{ width: 1280, label: 'Desktop' },
	{ width: 768, label: 'Tablet' },
	{ width: 390, label: 'Mobile' }
];

export const ZOOMS = [0.5, 0.75, 1, 1.25] as const;

export const MIN_WIDTH = 240;
export const MAX_WIDTH = 3840;

export function zoomLabel(zoom: Zoom, scale: number): string {
	const pct = `${Math.round(scale * 100)}%`;
	return zoom === 'fit' ? `Fit · ${pct}` : pct;
}

export function viewportLabel(v: Viewport, fillWidth: number): string {
	return v === 'fill' ? `${Math.round(fillWidth)} × auto` : `${v} × auto`;
}

/** Parse a custom width typed by the user; null when out of range. */
export function parseWidth(text: string): number | null {
	const n = Number(text.trim().replace(/px$/i, ''));
	if (!Number.isInteger(n) || n < MIN_WIDTH || n > MAX_WIDTH) return null;
	return n;
}

/** Next zoom step in or out from the current scale. */
export function stepZoom(scale: number, dir: 1 | -1): number {
	if (dir > 0) return ZOOMS.find((z) => z > scale + 0.001) ?? ZOOMS[ZOOMS.length - 1];
	return [...ZOOMS].reverse().find((z) => z < scale - 0.001) ?? ZOOMS[0];
}

export interface StudioLayout {
	view: StudioView;
	viewport: Viewport;
	zoom: Zoom;
	/** Inspector panel beside the canvas. */
	inspector: boolean;
}

export const DEFAULT_LAYOUT: StudioLayout = { view: 'preview', viewport: 1280, zoom: 'fit', inspector: true };

/** Validate a layout read back from storage. */
export function parseLayout(raw: string | null): StudioLayout {
	try {
		const o = JSON.parse(raw ?? '') as Partial<StudioLayout>;
		const view = o.view === 'split' || o.view === 'code' ? o.view : 'preview';
		const viewport = o.viewport === 'fill' || (typeof o.viewport === 'number' && o.viewport >= MIN_WIDTH && o.viewport <= MAX_WIDTH) ? o.viewport : 1280;
		const zoom = o.zoom === 'fit' || (typeof o.zoom === 'number' && o.zoom >= 0.25 && o.zoom <= 2) ? o.zoom : 'fit';
		return { view, viewport, zoom, inspector: o.inspector !== false };
	} catch {
		return { ...DEFAULT_LAYOUT };
	}
}

/** CSS-only change sets can be hot-swapped; anything else reloads the page. */
export function onlyStyles(paths: string[]): boolean {
	return paths.length > 0 && paths.every((p) => p.toLowerCase().endsWith('.css'));
}
