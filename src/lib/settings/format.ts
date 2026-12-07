import type { ModelRow, ProviderRow, UsageRow } from '#lib/ipc/llm.ts';

/** 128000 → "128K", 1047576 → "1M". */
export function tokens(n: number | null | undefined): string {
	if (n == null) return '—';
	if (n >= 1_000_000) {
		const m = n / 1_000_000;
		return `${Math.abs(m - Math.round(m)) < 0.05 ? Math.round(m) : m.toFixed(1)}M`;
	}
	if (n >= 1000) return `${Math.round(n / 1000)}K`;
	return String(n);
}

/** Thousands separators for token counts in tables. */
export function count(n: number | null | undefined): string {
	return n == null ? '—' : n.toLocaleString('en-US');
}

export function usd(n: number | null | undefined): string {
	if (n == null) return '—';
	if (n === 0) return '$0';
	if (n < 0.01) return `$${n.toFixed(4)}`;
	return `$${n.toFixed(2)}`;
}

export function ms(n: number | null | undefined): string {
	if (n == null) return '—';
	return n >= 10_000 ? `${(n / 1000).toFixed(1)} s` : `${n} ms`;
}

/** "just now", "4 min ago", "today 09:12", "yesterday 18:40", "3 Mar". */
export function ago(at: number, now = Date.now()): string {
	const d = now - at;
	if (d < 45_000) return 'just now';
	if (d < 3_600_000) return `${Math.round(d / 60_000)} min ago`;
	const t = new Date(at);
	const hm = t.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
	const today = new Date(now);
	const startOfToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
	if (at >= startOfToday) return `today ${hm}`;
	if (at >= startOfToday - 86_400_000) return `yesterday ${hm}`;
	return t.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
}

export const kindLabel = (k: ProviderRow['kind']) => (k === 'azure' ? 'Azure OpenAI' : 'OpenAI-compatible');

/** Effective capability: override, else detected; `null` = unknown (not tested). */
export const tools = (m: ModelRow) => m.toolsOverride ?? m.toolsDetected;
export const vision = (m: ModelRow) => m.visionOverride ?? m.visionDetected;

export type WireApi = 'chatCompletions' | 'responses';

/** Same guess as `WireApi::guess` in Rust: Responses for OpenAI reasoning families. */
export function guessApi(model: string): WireApi {
	const m = model.toLowerCase().split('/').pop() ?? '';
	const oSeries = /^o\d/.test(m);
	const gpt = /^gpt-(\d)/.exec(m);
	return oSeries || (gpt && Number(gpt[1]) >= 5) || m.includes('codex') ? 'responses' : 'chatCompletions';
}

/** The API calls use: the user's choice, else what worked, else the guess. */
export const api = (m: ModelRow): WireApi => m.apiOverride ?? m.apiDetected ?? guessApi(m.name);
export const apiLabel = (a: WireApi) => (a === 'responses' ? 'Responses' : 'Chat Completions');

export function providerStatus(p: ProviderRow): 'ok' | 'error' | 'untested' {
	if (!p.lastTest) return 'untested';
	return p.lastTest.ok ? 'ok' : 'error';
}

/** Hosts that need "Allow local network". */
export function looksPrivate(url: string): boolean {
	let host: string;
	try {
		host = new URL(url.trim()).hostname.replace(/^\[|\]$/g, '').toLowerCase();
	} catch {
		return false;
	}
	if (host === 'localhost' || host.endsWith('.localhost') || host.endsWith('.local') || host === '::1') return true;
	const m = host.match(/^(\d+)\.(\d+)\.(\d+)\.(\d+)$/);
	if (!m) return /^f[cd][0-9a-f]{2}:/.test(host) || host.startsWith('fe80:');
	const [a, b] = [Number(m[1]), Number(m[2])];
	return (
		a === 127 ||
		a === 10 ||
		a === 0 ||
		(a === 172 && b >= 16 && b <= 31) ||
		(a === 192 && b === 168) ||
		(a === 169 && b === 254) ||
		(a === 100 && b >= 64 && b <= 127)
	);
}

/** Usage row token summary, e.g. "1,204 in · 88 out" (+ " est."). */
export function usageTokens(u: UsageRow): string {
	if (u.promptTokens == null && u.completionTokens == null) return '—';
	const s = `${count(u.promptTokens)} in · ${count(u.completionTokens)} out`;
	return u.estimated ? `${s} est.` : s;
}
