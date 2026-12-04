/** Computed styles grouped for the Inspector, skipping values that say nothing. */

import type { InspectProp, Rect } from '#lib/bridge/protocol.ts';

export interface StyleRow {
	label: string;
	value: string;
	/** A colour to show as a swatch. */
	color?: string;
}

export interface StyleGroup {
	title: string;
	rows: StyleRow[];
}

type Styles = Partial<Record<InspectProp, string>>;

const TRANSPARENT = /^(transparent|rgba\(0, 0, 0, 0\))$/;
const ZEROS = /^(0px\s*)+$/;

/** First family, unquoted: `"Instrument Serif", serif` → `Instrument Serif`. */
export function firstFamily(v: string): string {
	return (v.split(',')[0] ?? '').trim().replace(/^["']|["']$/g, '');
}

/** `rgb(31, 27, 22)` → `#1f1b16`; keeps alpha as `rgba` and anything else as is. */
export function hexColor(v: string): string {
	const m = /^rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)$/.exec(v.trim());
	if (!m) return v;
	if (m[4] !== undefined && Number(m[4]) < 1) return v;
	return `#${[m[1], m[2], m[3]].map((n) => Number(n).toString(16).padStart(2, '0')).join('')}`;
}

/** `16px 0px 16px 0px` → `16px 0`; equal sides collapse. */
export function boxValue(v: string): string {
	const parts = v.trim().split(/\s+/).map((p) => (p === '0px' ? '0' : p));
	const [t, r = t, b = t, l = r] = parts;
	if (t === r && r === b && b === l) return t;
	if (t === b && r === l) return `${t} ${r}`;
	if (r === l) return `${t} ${r} ${b}`;
	return `${t} ${r} ${b} ${l}`;
}

export function styleGroups(s: Styles, rect: Rect | null): StyleGroup[] {
	const layout: StyleRow[] = [];
	const type: StyleRow[] = [];
	const fill: StyleRow[] = [];
	const has = (k: InspectProp) => s[k] !== undefined && s[k] !== '';
	const v = (k: InspectProp) => s[k] ?? '';

	if (has('display')) layout.push({ label: 'Display', value: v('display') });
	if (has('position') && v('position') !== 'static') layout.push({ label: 'Position', value: v('position') });
	if (rect) layout.push({ label: 'Size', value: `${Math.round(rect.w)} × ${Math.round(rect.h)}` });
	if (has('margin') && !ZEROS.test(v('margin'))) layout.push({ label: 'Margin', value: boxValue(v('margin')) });
	if (has('padding') && !ZEROS.test(v('padding'))) layout.push({ label: 'Padding', value: boxValue(v('padding')) });
	const flex = /flex/.test(v('display'));
	const grid = /grid/.test(v('display'));
	if ((flex || grid) && has('gap') && !/^normal/.test(v('gap'))) layout.push({ label: 'Gap', value: boxValue(v('gap')) });
	if (flex && has('flex-direction')) layout.push({ label: 'Direction', value: v('flex-direction') });
	if ((flex || grid) && has('justify-content') && v('justify-content') !== 'normal') layout.push({ label: 'Justify', value: v('justify-content') });
	if ((flex || grid) && has('align-items') && v('align-items') !== 'normal') layout.push({ label: 'Align', value: v('align-items') });
	if (grid && has('grid-template-columns') && v('grid-template-columns') !== 'none') layout.push({ label: 'Columns', value: v('grid-template-columns') });

	if (has('font-family')) type.push({ label: 'Font', value: firstFamily(v('font-family')) });
	if (has('font-size')) type.push({ label: 'Size · weight', value: `${v('font-size')} · ${v('font-weight') || '400'}` });
	if (has('line-height')) type.push({ label: 'Line height', value: v('line-height') });
	if (has('letter-spacing') && v('letter-spacing') !== 'normal' && v('letter-spacing') !== '0px') type.push({ label: 'Letter spacing', value: v('letter-spacing') });
	if (has('text-align') && !/^(start|left)$/.test(v('text-align'))) type.push({ label: 'Align', value: v('text-align') });
	if (has('color')) type.push({ label: 'Color', value: hexColor(v('color')), color: v('color') });

	if (has('background-color') && !TRANSPARENT.test(v('background-color'))) fill.push({ label: 'Background', value: hexColor(v('background-color')), color: v('background-color') });
	if (has('background-image') && v('background-image') !== 'none') fill.push({ label: 'Image', value: v('background-image') });
	if (has('border') && !/^0px/.test(v('border'))) fill.push({ label: 'Border', value: v('border').replace(/rgba?\([^)]*\)/, (c) => hexColor(c)) });
	if (has('border-radius') && !ZEROS.test(v('border-radius'))) fill.push({ label: 'Radius', value: boxValue(v('border-radius')) });
	if (has('box-shadow') && v('box-shadow') !== 'none') fill.push({ label: 'Shadow', value: v('box-shadow') });
	if (has('opacity') && v('opacity') !== '1') fill.push({ label: 'Opacity', value: v('opacity') });
	if (has('overflow') && v('overflow') !== 'visible') fill.push({ label: 'Overflow', value: v('overflow') });
	if (has('z-index') && v('z-index') !== 'auto') fill.push({ label: 'Z-index', value: v('z-index') });

	return [
		{ title: 'Layout', rows: layout },
		{ title: 'Typography', rows: type },
		{ title: 'Fill & border', rows: fill }
	].filter((g) => g.rows.length);
}
