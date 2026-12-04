/** Where to put a floating box (tooltip, tour card) next to an anchor. */

export type Side = 'top' | 'bottom' | 'left' | 'right';

export interface Rect {
	top: number;
	left: number;
	width: number;
	height: number;
}

export interface Placed {
	top: number;
	left: number;
	side: Side;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)));

/**
 * Put a `w`×`h` box on `side` of `anchor`, `gap` px away, inside a viewport
 * of `vw`×`vh` with `margin` px to spare. If that side has no room, the
 * opposite side is tried, then the other axis, then whichever side has the
 * most room. The box slides along the side to stay on screen.
 */
export function place(
	anchor: Rect,
	w: number,
	h: number,
	vw: number,
	vh: number,
	side: Side = 'bottom',
	gap = 8,
	margin = 8
): Placed {
	const room: Record<Side, number> = {
		top: anchor.top - margin,
		bottom: vh - (anchor.top + anchor.height) - margin,
		left: anchor.left - margin,
		right: vw - (anchor.left + anchor.width) - margin
	};
	const need = (s: Side) => (s === 'top' || s === 'bottom' ? h : w) + gap;
	const opposite: Record<Side, Side> = { top: 'bottom', bottom: 'top', left: 'right', right: 'left' };
	const cross: Record<Side, Side[]> = { top: ['bottom', 'right', 'left'], bottom: ['top', 'right', 'left'], left: ['right', 'bottom', 'top'], right: ['left', 'bottom', 'top'] };
	const order: Side[] = [side, opposite[side], ...cross[side].filter((s) => s !== opposite[side])];
	const fits = order.find((s) => room[s] >= need(s));
	const chosen = fits ?? (Object.keys(room) as Side[]).reduce((a, b) => (room[b] - need(b) > room[a] - need(a) ? b : a));

	let top: number;
	let left: number;
	if (chosen === 'top' || chosen === 'bottom') {
		top = chosen === 'top' ? anchor.top - gap - h : anchor.top + anchor.height + gap;
		left = clamp(anchor.left + anchor.width / 2 - w / 2, margin, vw - margin - w);
	} else {
		left = chosen === 'left' ? anchor.left - gap - w : anchor.left + anchor.width + gap;
		top = clamp(anchor.top + anchor.height / 2 - h / 2, margin, vh - margin - h);
	}
	return { top: Math.round(clamp(top, margin, vh - margin - h)), left: Math.round(clamp(left, margin, vw - margin - w)), side: chosen };
}

/** Split "Undo  ⌘Z" (two or more spaces) into the label and its shortcut. */
export function splitTip(tip: string): { text: string; kbd: string | null } {
	const m = /^(.*\S)\s{2,}(\S.*)$/.exec(tip.trim());
	return m ? { text: m[1], kbd: m[2] } : { text: tip.trim(), kbd: null };
}
