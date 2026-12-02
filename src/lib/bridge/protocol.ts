/**
 * Messages between the Studio (parent window) and the bridge script injected into
 * the sandboxed preview iframe. They travel over a MessagePort handed to the
 * bridge in a one-time handshake. Everything the bridge sends is untrusted: the
 * previewed page runs in the same realm as the bridge and could forge messages.
 */

export const BRIDGE_VERSION = 1;

/** Handshake posted to the iframe window, with the port as transfer. */
export interface ConnectMessage {
	kiln: 'connect';
	version: number;
}

export interface Rect {
	x: number;
	y: number;
	w: number;
	h: number;
}

export type PreviewMode = 'select' | 'interact';

/** Parent → bridge */
export type ToBridge =
	| { type: 'setMode'; mode: PreviewMode }
	| { type: 'select'; ids: string[] }
	| { type: 'beginEdit'; id: string }
	| { type: 'endEdit'; id: string; revertTo?: string }
	| { type: 'restoreScroll'; x: number; y: number }
	/** Re-fetch the stylesheets loaded from these project-relative paths. */
	| { type: 'reloadStyles'; files: string[] };

/** Bridge → parent */
export type FromBridge =
	| { type: 'ready'; path: string; title: string; scroll: { x: number; y: number } }
	| { type: 'hover'; id: string | null; rect: Rect | null; runtimeTag: string | null }
	| { type: 'click'; id: string | null; rect: Rect | null; shift: boolean }
	| { type: 'dblclick'; id: string }
	| { type: 'rects'; rects: Record<string, Rect> }
	| { type: 'scroll'; x: number; y: number }
	| { type: 'textCommitted'; id: string; text: string }
	| { type: 'editCancelled'; id: string }
	| { type: 'pageError'; message: string }
	/** Answer to reloadStyles: how many <link>s were swapped (0 = reload the page). */
	| { type: 'stylesReloaded'; matched: number; ms: number };

const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const str = (v: unknown, max = 256): v is string => typeof v === 'string' && v.length <= max;
const idOrNull = (v: unknown) => v === null || (str(v, 32) && /^e\d+$/.test(v));
const rectOrNull = (v: unknown): boolean => {
	if (v === null) return true;
	if (typeof v !== 'object') return false;
	const r = v as Record<string, unknown>;
	return num(r.x) && num(r.y) && num(r.w) && num(r.h);
};

/** Validate a message from the bridge; returns null for anything malformed. */
export function parseFromBridge(data: unknown): FromBridge | null {
	if (!data || typeof data !== 'object') return null;
	const m = data as Record<string, unknown>;
	switch (m.type) {
		case 'ready': {
			const s = m.scroll as Record<string, unknown> | undefined;
			return str(m.path, 2048) && str(m.title, 1024) && s && num(s.x) && num(s.y)
				? (m as FromBridge)
				: null;
		}
		case 'hover':
			return idOrNull(m.id) && rectOrNull(m.rect) && (m.runtimeTag === null || str(m.runtimeTag, 64))
				? (m as FromBridge)
				: null;
		case 'click':
			return idOrNull(m.id) && rectOrNull(m.rect) && typeof m.shift === 'boolean' ? (m as FromBridge) : null;
		case 'dblclick':
		case 'editCancelled':
			return idOrNull(m.id) && m.id !== null ? (m as FromBridge) : null;
		case 'rects': {
			if (!m.rects || typeof m.rects !== 'object') return null;
			const entries = Object.entries(m.rects as Record<string, unknown>);
			return entries.length <= 500 && entries.every(([k, v]) => idOrNull(k) && v !== null && rectOrNull(v))
				? (m as FromBridge)
				: null;
		}
		case 'scroll':
			return num(m.x) && num(m.y) ? (m as FromBridge) : null;
		case 'textCommitted':
			return idOrNull(m.id) && m.id !== null && str(m.text, 20_000) ? (m as FromBridge) : null;
		case 'pageError':
			return str(m.message, 4096) ? (m as FromBridge) : null;
		case 'stylesReloaded':
			return num(m.matched) && m.matched >= 0 && num(m.ms) ? (m as FromBridge) : null;
		default:
			return null;
	}
}
