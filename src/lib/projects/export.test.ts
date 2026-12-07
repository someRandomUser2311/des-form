import { describe, expect, it } from 'vitest';
import { DEFAULT_CONTEXT, pdfLayouts, pngChoices, pngSuffix, pngTarget } from './export.ts';

describe('export choices', () => {
	it('offers one page per slide only for decks', () => {
		expect(pdfLayouts(true)[0].id).toBe('slides');
		expect(pdfLayouts(false).map((l) => l.id)).toEqual(['page', 'a4', 'letter']);
	});

	it('PNG targets follow the selection and slides', () => {
		const none = pngChoices(DEFAULT_CONTEXT);
		expect(none.find((c) => c.id === 'element')?.disabled).toBe(true);
		expect(none.some((c) => c.id === 'slide')).toBe(false);
		const ctx = { ...DEFAULT_CONTEXT, selection: 'e12', slides: 6, slide: 2 };
		expect(pngChoices(ctx).find((c) => c.id === 'slide')?.hint).toBe('Slide 3 of 6');
		expect(pngTarget('element', ctx)).toEqual({ kind: 'element', id: 'e12' });
		expect(pngTarget('slide', ctx)).toEqual({ kind: 'slide', index: 2 });
		expect(pngTarget('element', DEFAULT_CONTEXT)).toEqual({ kind: 'page' });
		expect(pngSuffix('slide', ctx)).toBe('-slide-3');
	});
});
