/**
 * The Usage page's numbers (requirements TU-4): filters, totals, tokens per
 * day and breakdowns, computed from the usage log entries.
 */
import type { UsageEntry_Serialize as UsageEntry, UsageQuery_Deserialize as UsageQuery } from '#lib/ipc/bindings.ts';

export type { UsageEntry };

export const RANGES = [7, 30, 90] as const;
export type Range = (typeof RANGES)[number];

export interface Filters {
	days: Range;
	projectId: string | null;
	chatId: string | null;
	/** `model · provider`, see {@link modelKey}. */
	model: string | null;
	role: string | null;
}

export const NO_FILTERS: Filters = { days: 30, projectId: null, chatId: null, model: null, role: null };

const DAY = 86_400_000;

export const modelKey = (e: UsageEntry) => `${e.row.model} · ${e.row.providerName}`;
/** Calls outside the agent (scratch chat, connection tests) have no role. */
export const roleKey = (e: UsageEntry) => e.row.role ?? 'other';
const input = (e: UsageEntry) => e.row.promptTokens ?? 0;
const cached = (e: UsageEntry) => Math.min(e.row.cachedTokens ?? 0, input(e));
const output = (e: UsageEntry) => e.row.completionTokens ?? 0;

export function applyFilters(entries: UsageEntry[], f: Filters, now = Date.now()): UsageEntry[] {
	const since = startOfDay(now) - (f.days - 1) * DAY;
	return entries.filter(
		(e) =>
			e.row.at >= since &&
			(!f.projectId || e.row.projectId === f.projectId) &&
			(!f.chatId || e.row.chatId === f.chatId) &&
			(!f.model || modelKey(e) === f.model) &&
			(!f.role || roleKey(e) === f.role)
	);
}

/** The CSV export's query for the same filters. */
export function toQuery(f: Filters): UsageQuery {
	const [model, provider] = f.model ? f.model.split(' · ') : [null, null];
	return { days: f.days, projectId: f.projectId, chatId: f.chatId, model, providerName: provider ?? null, role: f.role === 'other' ? null : f.role };
}

export function median(xs: number[]): number | null {
	if (!xs.length) return null;
	const s = [...xs].sort((a, b) => a - b);
	const m = Math.floor(s.length / 2);
	return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

export interface Totals {
	requests: number;
	/** Uncached input. */
	input: number;
	cached: number;
	output: number;
	estimated: number;
	cost: number;
	/** Models with prices, of the models used. */
	pricedModels: number;
	models: number;
	medianTtft: number | null;
	medianTotal: number | null;
	errors: number;
	cancelled: number;
	retries: number;
	authFailures: number;
}

export function totals(entries: UsageEntry[]): Totals {
	const models = new Set<string>();
	const priced = new Set<string>();
	const t: Totals = { requests: entries.length, input: 0, cached: 0, output: 0, estimated: 0, cost: 0, pricedModels: 0, models: 0, medianTtft: null, medianTotal: null, errors: 0, cancelled: 0, retries: 0, authFailures: 0 };
	for (const e of entries) {
		const c = cached(e);
		t.input += input(e) - c;
		t.cached += c;
		t.output += output(e);
		if (e.row.estimated) t.estimated++;
		if (e.row.costUsd != null) {
			t.cost += e.row.costUsd;
			priced.add(modelKey(e));
		}
		models.add(modelKey(e));
		if (e.row.status === 'error') t.errors++;
		if (e.row.status === 'cancelled') t.cancelled++;
		t.retries += e.row.retries;
		if (e.row.httpStatus === 401 || e.row.httpStatus === 403) t.authFailures++;
	}
	t.models = models.size;
	t.pricedModels = priced.size;
	t.medianTtft = median(entries.map((e) => e.row.ttftMs).filter((x): x is number => x != null && x > 0));
	t.medianTotal = median(entries.map((e) => e.row.latencyMs));
	return t;
}

export function startOfDay(at: number): number {
	const d = new Date(at);
	return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

export interface Day {
	/** Local midnight. */
	at: number;
	input: number;
	cached: number;
	output: number;
	requests: number;
}

/** One bucket per local day, oldest first, `days` long and ending today. */
export function perDay(entries: UsageEntry[], days: number, now = Date.now()): Day[] {
	const today = startOfDay(now);
	const out: Day[] = [];
	for (let i = days - 1; i >= 0; i--) {
		// Step by calendar day, not 24h, so DST changes don't shift buckets.
		const d = new Date(today);
		d.setDate(d.getDate() - i);
		out.push({ at: d.getTime(), input: 0, cached: 0, output: 0, requests: 0 });
	}
	const index = new Map(out.map((d, i) => [d.at, i]));
	for (const e of entries) {
		const i = index.get(startOfDay(e.row.at));
		if (i == null) continue;
		const d = out[i];
		const c = cached(e);
		d.input += input(e) - c;
		d.cached += c;
		d.output += output(e);
		d.requests++;
	}
	return out;
}

export interface Group {
	key: string;
	label: string;
	/** Second line: provider, project… */
	sub: string;
	requests: number;
	input: number;
	cached: number;
	output: number;
	cost: number;
	/** Any request in the group had a price. */
	priced: boolean;
	estimated: boolean;
	compactions: number;
	tokens: number;
}

export function groupBy(entries: UsageEntry[], key: (e: UsageEntry) => string, label: (e: UsageEntry) => [string, string]): Group[] {
	const m = new Map<string, Group>();
	for (const e of entries) {
		const k = key(e);
		let g = m.get(k);
		if (!g) {
			const [l, sub] = label(e);
			g = { key: k, label: l, sub, requests: 0, input: 0, cached: 0, output: 0, cost: 0, priced: false, estimated: false, compactions: 0, tokens: 0 };
			m.set(k, g);
		}
		const c = cached(e);
		g.requests++;
		g.input += input(e) - c;
		g.cached += c;
		g.output += output(e);
		g.tokens += input(e) + output(e);
		if (e.row.costUsd != null) {
			g.cost += e.row.costUsd;
			g.priced = true;
		}
		if (e.row.estimated) g.estimated = true;
		if (e.row.purpose === 'compaction') g.compactions++;
	}
	return [...m.values()].sort((a, b) => b.tokens - a.tokens || a.label.localeCompare(b.label));
}

export const projectLabel = (e: UsageEntry) => e.projectName ?? (e.row.projectId ? 'Deleted project' : 'Outside projects');
export const chatLabel = (e: UsageEntry) => e.chatTitle ?? (e.row.chatId ? 'Deleted chat' : e.row.purpose === 'chat' ? 'Scratch chat' : purposeLabel(e.row.purpose));

export function purposeLabel(p: string): string {
	const known: Record<string, string> = { chat: 'Chat', agent: 'Agent run', test: 'Connection test', title: 'Chat title', label: 'Revision label', compaction: 'Compaction', vision: 'Vision' };
	return known[p] ?? p.charAt(0).toUpperCase() + p.slice(1);
}

/** Filter choices from what's in the log (projects, chats of the chosen project, models, roles). */
export function options(entries: UsageEntry[], projectId: string | null) {
	const projects = new Map<string, string>();
	const chats = new Map<string, string>();
	const models = new Set<string>();
	const roles = new Set<string>();
	for (const e of entries) {
		if (e.row.projectId) projects.set(e.row.projectId, projectLabel(e));
		if (projectId && e.row.projectId === projectId && e.row.chatId) chats.set(e.row.chatId, chatLabel(e));
		models.add(modelKey(e));
		roles.add(roleKey(e));
	}
	const sorted = (m: Map<string, string>) => [...m].sort((a, b) => a[1].localeCompare(b[1])).map(([id, name]) => ({ id, name }));
	return { projects: sorted(projects), chats: sorted(chats), models: [...models].sort(), roles: [...roles] };
}

/** A round step for the chart's y axis: about four lines up to `max`. */
export function niceStep(max: number): number {
	if (max <= 0) return 1;
	const step = Math.pow(10, Math.floor(Math.log10(max / 4)));
	return [1, 2, 2.5, 5, 10].map((m) => m * step).find((s) => max / s <= 4.5) ?? step * 10;
}

/** 1234 → "1.2k", 2_500_000 → "2.5M". */
export function short(n: number): string {
	if (n >= 1e6) return `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)}M`;
	if (n >= 1e3) return `${(n / 1e3).toFixed(n >= 1e5 ? 0 : 1)}k`;
	return String(Math.round(n));
}

export function money(n: number | null): string {
	if (n == null) return '—';
	if (n > 0 && n < 0.01) return '<$0.01';
	return `$${n.toFixed(2)}`;
}
