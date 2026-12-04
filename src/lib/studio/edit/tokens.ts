/**
 * Design tokens from the project's `tokens.css`, and how style values relate to
 * them: which token a computed value matches, and which one a typed value
 * snaps to. Values that match none are "raw" and flagged in the style panel.
 */

export type TokenKind = 'color' | 'space' | 'radius' | 'size' | 'font' | 'weight' | 'leading' | 'shadow' | 'other';

export interface Token {
	/** Without the leading `--`. */
	name: string;
	/** As written. */
	value: string;
	/** With `var()` references to other tokens resolved. */
	resolved: string;
	kind: TokenKind;
}

const DECL = /--([A-Za-z0-9_-]+)\s*:\s*([^;}]+)/g;

function stripComments(css: string): string {
	return css.replace(/\/\*[\s\S]*?\*\//g, '');
}

function kindOf(name: string, value: string): TokenKind {
	const n = name.toLowerCase();
	if (/shadow/.test(n)) return 'shadow';
	if (/radius|rounded/.test(n)) return 'radius';
	if (/weight/.test(n)) return 'weight';
	if (/leading|line-height/.test(n)) return 'leading';
	if (/^(space|spacing|gap|gutter|size-\d)/.test(n)) return 'space';
	if (/^(font|family)/.test(n) && !/size/.test(n)) return 'font';
	if (/^(text|font-size|fs)-/.test(n) && toPx(value) !== null) return 'size';
	if (colorHex(value)) return 'color';
	return 'other';
}

/** Custom properties declared anywhere in the file (normally `:root`). Later declarations win. */
export function parseTokens(css: string): Token[] {
	const raw = new Map<string, string>();
	for (const m of stripComments(css).matchAll(DECL)) raw.set(m[1], m[2].trim());
	const resolve = (v: string, depth = 0): string =>
		depth > 8 ? v : v.replace(/var\(\s*--([A-Za-z0-9_-]+)\s*(?:,\s*([^)]*))?\)/g, (_, n: string, fb?: string) => (raw.has(n) ? resolve(raw.get(n)!, depth + 1) : (fb ?? '').trim()));
	return [...raw].map(([name, value]) => {
		const resolved = resolve(value);
		return { name, value, resolved, kind: kindOf(name, resolved) };
	});
}

/** `#abc`, `#aabbcc`, `rgb(…)`, `rgb(… / 1)` → `#aabbcc`; null for anything else (or transparent). */
export function colorHex(v: string): string | null {
	const s = v.trim().toLowerCase();
	let m = /^#([0-9a-f]{3})$/.exec(s);
	if (m) return `#${[...m[1]].map((c) => c + c).join('')}`;
	m = /^#([0-9a-f]{6})(ff)?$/.exec(s);
	if (m) return `#${m[1]}`;
	m = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)\s*(?:[,/]\s*([\d.]+%?))?\s*\)$/.exec(s);
	if (!m) return null;
	if (m[4] !== undefined) {
		const a = m[4].endsWith('%') ? Number(m[4].slice(0, -1)) / 100 : Number(m[4]);
		if (a < 1) return null;
	}
	return `#${[m[1], m[2], m[3]].map((n) => Math.min(255, Number(n)).toString(16).padStart(2, '0')).join('')}`;
}

/** `16px`, `1rem`, `0` → pixels (rem at 16px); null for other units. */
export function toPx(v: string, rem = 16): number | null {
	const m = /^(-?[\d.]+)(px|rem|em)?$/.exec(v.trim());
	if (!m) return null;
	const n = Number(m[1]);
	if (!Number.isFinite(n)) return null;
	if (!m[2]) return n === 0 ? 0 : null;
	return m[2] === 'px' ? n : n * rem;
}

/** Token kinds that fit a CSS property. */
export function kindsFor(prop: string): TokenKind[] {
	if (prop === 'color' || prop === 'background-color' || prop.endsWith('-color')) return ['color'];
	if (prop === 'font-size') return ['size'];
	if (prop === 'font-family') return ['font'];
	if (prop === 'font-weight') return ['weight'];
	if (prop === 'line-height') return ['leading'];
	if (prop.endsWith('radius')) return ['radius'];
	if (prop === 'box-shadow') return ['shadow'];
	if (/^(margin|padding|gap|row-gap|column-gap|width|height|top|right|bottom|left)/.test(prop)) return ['space'];
	return [];
}

const firstFamily = (v: string) => v.split(',')[0].trim().replace(/^["']|["']$/g, '').toLowerCase();

/** The token whose value equals this (computed) value, for the property's kinds. */
export function matchToken(tokens: Token[], prop: string, value: string): Token | null {
	const kinds = kindsFor(prop);
	const pool = tokens.filter((t) => kinds.includes(t.kind));
	if (!pool.length) return null;
	const v = value.trim();
	const ref = /^var\(\s*--([A-Za-z0-9_-]+)/.exec(v);
	if (ref) return pool.find((t) => t.name === ref[1]) ?? null;
	if (kinds.includes('color')) {
		const hex = colorHex(v);
		return hex ? (pool.find((t) => colorHex(t.resolved) === hex) ?? null) : null;
	}
	if (kinds.includes('font')) return pool.find((t) => firstFamily(t.resolved) === firstFamily(v)) ?? null;
	const px = toPx(v);
	if (px !== null) return pool.find((t) => toPx(t.resolved) !== null && Math.abs(toPx(t.resolved)! - px) < 0.5) ?? null;
	return pool.find((t) => t.resolved.trim() === v) ?? null;
}

/**
 * The token a typed value snaps to: an exact match, or for lengths the nearest
 * token within `tolerance` px.
 */
export function snapToken(tokens: Token[], prop: string, value: string, tolerance = 2): Token | null {
	const exact = matchToken(tokens, prop, value);
	if (exact) return exact;
	const px = toPx(value);
	if (px === null || px === 0) return null;
	const kinds = kindsFor(prop);
	let best: Token | null = null;
	let dist = Infinity;
	for (const t of tokens) {
		if (!kinds.includes(t.kind)) continue;
		const tp = toPx(t.resolved);
		if (tp === null) continue;
		const d = Math.abs(tp - px);
		if (d <= tolerance && d < dist) {
			best = t;
			dist = d;
		}
	}
	return best;
}

/** Properties where a bare number means itself, not pixels. */
const UNITLESS = new Set(['line-height', 'font-weight', 'opacity', 'z-index', 'flex-grow', 'flex-shrink', 'order']);

/** What the user typed, as a CSS value: `16` → `16px` for lengths, `--x` → `var(--x)`. */
export function normalizeValue(prop: string, raw: string): string {
	const v = raw.trim();
	if (/^--[A-Za-z0-9_-]+$/.test(v)) return `var(${v})`;
	if (/^-?\d*\.?\d+$/.test(v) && !UNITLESS.has(prop)) return v === '0' ? '0' : `${v}px`;
	return v;
}
