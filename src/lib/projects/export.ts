/** Export dialog choices: what a PDF or PNG can show for this project and view. */
import type { PdfLayout, PngTarget } from '#lib/ipc/projects.ts';

/** What the Studio knows when it opens the dialog. */
export interface ExportContext {
	/** Layout width in CSS pixels (the viewport preset). */
	width: number;
	/** Viewport height in CSS pixels. */
	height: number;
	/** The selected element's preview id, when one element with source is selected. */
	selection: string | null;
	/** A short label for it (`h1.title`). */
	selectionLabel?: string | null;
	/** Slides in the preview, and the one in view. */
	slides: number;
	slide: number;
}

export const DEFAULT_CONTEXT: ExportContext = { width: 1280, height: 800, selection: null, slides: 0, slide: 0 };

export type PngChoice = 'page' | 'viewport' | 'element' | 'slide';

export function pdfLayouts(deck: boolean): { id: PdfLayout; label: string; hint: string }[] {
	const pages: { id: PdfLayout; label: string; hint: string }[] = [
		{ id: 'page', label: 'One long page', hint: 'The whole page, exactly as it scrolls' },
		{ id: 'a4', label: 'A4 pages', hint: 'Split between sections where possible' },
		{ id: 'letter', label: 'Letter pages', hint: 'Split between sections where possible' }
	];
	return deck ? [{ id: 'slides', label: 'One page per slide', hint: '16:9 pages, speaker notes left out' }, ...pages] : pages;
}

export function pngChoices(ctx: ExportContext): { id: PngChoice; label: string; hint: string; disabled: boolean }[] {
	const out: { id: PngChoice; label: string; hint: string; disabled: boolean }[] = [
		{ id: 'page', label: 'Whole page', hint: 'Everything, top to bottom', disabled: false },
		{ id: 'viewport', label: 'First screen', hint: `${ctx.width} × ${ctx.height}`, disabled: false },
		{
			id: 'element',
			label: 'Selected element',
			hint: ctx.selection ? (ctx.selectionLabel ?? 'The element selected in the preview') : 'Select one element in the preview first',
			disabled: !ctx.selection
		}
	];
	if (ctx.slides > 0) out.push({ id: 'slide', label: 'Current slide', hint: `Slide ${ctx.slide + 1} of ${ctx.slides}`, disabled: false });
	return out;
}

export function pngTarget(choice: PngChoice, ctx: ExportContext): PngTarget {
	if (choice === 'element' && ctx.selection) return { kind: 'element', id: ctx.selection };
	if (choice === 'slide') return { kind: 'slide', index: ctx.slide };
	if (choice === 'viewport') return { kind: 'viewport' };
	return { kind: 'page' };
}

/** File name suffix for a PNG choice: `site-slide-3.png`. */
export function pngSuffix(choice: PngChoice, ctx: ExportContext): string {
	if (choice === 'slide') return `-slide-${ctx.slide + 1}`;
	if (choice === 'element') return '-selection';
	if (choice === 'viewport') return '-screen';
	return '';
}
