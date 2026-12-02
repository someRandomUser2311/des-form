import type { ProviderInput, ProviderKind, ProviderRow } from '#lib/ipc/llm.ts';
import { looksPrivate } from './format.ts';

export const AZURE_API_VERSIONS = ['2024-10-21', '2024-06-01', '2025-01-01-preview', '2025-04-01-preview'];

export interface HeaderDraft {
	name: string;
	value: string;
	secret: boolean;
	/** A secret value is already stored; an empty `value` keeps it. */
	stored: boolean;
}

/** The provider form's state. `apiKey` is only ever typed by the user. */
export interface ProviderDraft {
	id: string | null;
	kind: ProviderKind;
	name: string;
	baseUrl: string;
	apiKey: string;
	/** Edit mode: a key is stored and the user hasn't chosen to replace it. */
	keepKey: boolean;
	keyHint: string | null;
	azureApiVersion: string;
	azureV1Route: boolean;
	headers: HeaderDraft[];
	allowPrivateNetwork: boolean;
	/** The user changed the switch, so stop guessing it from the URL. */
	privateTouched: boolean;
	/** OpenAI-compatible: optional model to test with. Azure: deployment names, comma-separated. */
	models: string;
}

export function emptyDraft(kind: ProviderKind = 'openai'): ProviderDraft {
	return {
		id: null,
		kind,
		name: '',
		baseUrl: '',
		apiKey: '',
		keepKey: false,
		keyHint: null,
		azureApiVersion: AZURE_API_VERSIONS[0],
		azureV1Route: false,
		headers: [],
		allowPrivateNetwork: false,
		privateTouched: false,
		models: ''
	};
}

export function draftFrom(p: ProviderRow, modelNames: string[] = []): ProviderDraft {
	return {
		id: p.id,
		kind: p.kind,
		name: p.name,
		baseUrl: p.baseUrl,
		apiKey: '',
		keepKey: p.keyHint != null,
		keyHint: p.keyHint,
		azureApiVersion: p.azureApiVersion ?? AZURE_API_VERSIONS[0],
		azureV1Route: p.azureV1Route,
		headers: p.headers.map((h) => ({ name: h.name, value: h.value ?? '', secret: h.secret, stored: h.secret })),
		allowPrivateNetwork: p.allowPrivateNetwork,
		privateTouched: true,
		models: p.kind === 'azure' ? modelNames.join(', ') : ''
	};
}

/** Keep "Allow local network" in step with the URL until the user flips it. */
export function syncPrivate(d: ProviderDraft): void {
	if (!d.privateTouched) d.allowPrivateNetwork = looksPrivate(d.baseUrl);
}

export function modelList(d: ProviderDraft): string[] {
	const seen = new Set<string>();
	return d.models
		.split(/[,\n]/)
		.map((s) => s.trim())
		.filter((s) => s && !seen.has(s) && seen.add(s));
}

export function defaultName(d: ProviderDraft): string {
	if (d.name.trim()) return d.name.trim();
	try {
		const host = new URL(d.baseUrl.trim()).hostname;
		if (d.kind === 'azure') return `Azure — ${host.split('.')[0]}`;
		if (host === 'localhost' || host === '127.0.0.1') return 'Local endpoint';
		return host;
	} catch {
		return d.kind === 'azure' ? 'Azure OpenAI' : 'OpenAI-compatible';
	}
}

/** First problem with the form, or null. */
export function validate(d: ProviderDraft): string | null {
	const url = d.baseUrl.trim();
	if (!url) return d.kind === 'azure' ? 'Enter the resource endpoint.' : 'Enter the base URL.';
	let parsed: URL;
	try {
		parsed = new URL(url);
	} catch {
		return 'That URL isn’t valid. Include http:// or https://.';
	}
	if (parsed.protocol === 'http:' && !d.allowPrivateNetwork) {
		return 'Plain http only works with “Allow local network” on. Use https for remote endpoints.';
	}
	if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return 'Use an http or https URL.';
	if (!d.keepKey && !d.apiKey.trim() && d.kind === 'azure') return 'Enter the API key (Key 1 or Key 2).';
	if (d.kind === 'azure' && !d.azureV1Route && modelList(d).length === 0) return 'Enter at least one deployment name.';
	const names = new Set<string>();
	for (const h of d.headers) {
		const n = h.name.trim().toLowerCase();
		if (!n) return 'Every extra header needs a name.';
		if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(n)) return `“${h.name}” isn’t a valid header name.`;
		if (names.has(n)) return `Header “${h.name}” is listed twice.`;
		names.add(n);
		if (!h.value && !(h.secret && h.stored)) return `Header “${h.name}” has no value.`;
	}
	return null;
}

export function toInput(d: ProviderDraft): ProviderInput {
	return {
		id: d.id,
		kind: d.kind,
		name: defaultName(d),
		baseUrl: d.baseUrl.trim(),
		azureApiVersion: d.kind === 'azure' ? d.azureApiVersion.trim() || null : null,
		azureV1Route: d.kind === 'azure' && d.azureV1Route,
		headers: d.headers.map((h) => ({
			name: h.name.trim(),
			secret: h.secret,
			// An empty secret field keeps the stored value.
			value: h.secret && h.stored && !h.value ? null : h.value
		})),
		allowPrivateNetwork: d.allowPrivateNetwork,
		apiKey: d.keepKey ? null : d.apiKey.trim()
	};
}
