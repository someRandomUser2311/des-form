import { isTauri } from '@tauri-apps/api/core';
import {
	commands,
	type AssetMode,
	type EditResult_Serialize,
	type ElementEdit_Deserialize as ElementEdit,
	type ElementHtml,
	type ElementInfo_Serialize,
	type FileMap_Serialize,
	type OpenedFolder_Serialize,
	type StyleTargets_Serialize,
	type TextEditOutcome_Serialize
} from './bindings';

export type { AssetMode, ElementEdit, ElementHtml };
export type EditResult = EditResult_Serialize;
export type StyleTargets = StyleTargets_Serialize;
export type ElementInfo = ElementInfo_Serialize;
export type FileMap = FileMap_Serialize;
export type OpenedFolder = OpenedFolder_Serialize;
export type TextEditOutcome = TextEditOutcome_Serialize;

/**
 * The preview's backend. Inside the app it is the Tauri commands and the
 * `kiln-preview` scheme; in a plain browser (vite dev, Playwright) it is the
 * `preview-devserver` tool on 127.0.0.1:4310, which runs the same Rust code.
 */
export interface PreviewApi {
	kind: 'tauri' | 'devserver';
	origin(): Promise<string>;
	/** A folder to open on startup (KILN_DEV_OPEN, or the dev server's first project). */
	initialFolder(): Promise<OpenedFolder | null>;
	openFolder(path: string): Promise<OpenedFolder>;
	elementMap(projectId: string, file: string): Promise<FileMap>;
	/** One element's source as written in the file. */
	elementHtml(projectId: string, file: string, elementId: string): Promise<ElementHtml>;
	editText(projectId: string, file: string, elementId: string, text: string, baseHash: string): Promise<TextEditOutcome>;
	/** Where a style change for the element can go (its class rule, or inline). */
	styleTargets(projectId: string, file: string, elementId: string): Promise<StyleTargets>;
	/** A manual edit (style, link, image, delete, duplicate, move). */
	editElement(projectId: string, file: string, elementId: string, edit: ElementEdit, baseHash: string): Promise<EditResult>;
	setAssetMode(mode: AssetMode): Promise<void>;
	log(message: string): void;
}

/** An IPC / HTTP error, keeping the backend's kind (`conflict` when the file changed). */
export class PreviewError extends Error {
	constructor(
		message: string,
		readonly kind: string = 'internal'
	) {
		super(message);
	}
}

/** Normalise IPC / HTTP errors (`{ kind, message }`) to an Error. */
function toError(e: unknown): Error {
	if (e instanceof Error) return e;
	if (e && typeof e === 'object' && 'message' in e) {
		const o = e as { message: unknown; kind?: unknown };
		return new PreviewError(String(o.message), typeof o.kind === 'string' ? o.kind : 'internal');
	}
	return new Error(String(e));
}

const tauriApi: PreviewApi = {
	kind: 'tauri',
	origin: () => commands.previewOrigin(),
	async initialFolder() {
		const start = await commands.devStartup();
		return start?.openFolder ? tauriApi.openFolder(start.openFolder) : null;
	},
	openFolder: (path) => commands.debugOpenFolder(path).catch((e) => Promise.reject(toError(e))),
	elementMap: (projectId, file) => commands.previewElementMap(projectId, file).catch((e) => Promise.reject(toError(e))),
	elementHtml: (projectId, file, elementId) =>
		commands.previewElementHtml(projectId, file, elementId).catch((e) => Promise.reject(toError(e))),
	editText: (projectId, file, elementId, text, baseHash) =>
		commands.previewEditText(projectId, file, elementId, text, baseHash).catch((e) => Promise.reject(toError(e))),
	styleTargets: (projectId, file, elementId) =>
		commands.previewStyleTargets(projectId, file, elementId).catch((e) => Promise.reject(toError(e))),
	editElement: (projectId, file, elementId, edit, baseHash) =>
		commands.previewEditElement(projectId, file, elementId, edit, baseHash).catch((e) => Promise.reject(toError(e))),
	setAssetMode: (mode) =>
		commands.setPreviewAssetMode(mode).then(
			() => undefined,
			(e) => Promise.reject(toError(e))
		),
	log: (message) => void commands.devLog(message).catch(() => {})
};

export const DEVSERVER = 'http://127.0.0.1:4310';

async function http<T>(path: string, init?: RequestInit): Promise<T> {
	const res = await fetch(`${DEVSERVER}${path}`, {
		...init,
		headers: init?.body ? { 'content-type': 'application/json' } : undefined
	});
	if (!res.ok) throw toError(await res.json().catch(() => ({ message: `HTTP ${res.status}` })));
	return res.status === 204 ? (undefined as T) : res.json();
}

const devserverApi: PreviewApi = {
	kind: 'devserver',
	origin: async () => DEVSERVER,
	async initialFolder() {
		const list = await http<OpenedFolder[]>('/api/projects');
		return list[0] ?? null;
	},
	openFolder: (path) => http('/api/open', { method: 'POST', body: JSON.stringify({ path }) }),
	elementMap: (projectId, file) =>
		http(`/api/elements?projectId=${encodeURIComponent(projectId)}&file=${encodeURIComponent(file)}`),
	elementHtml: (projectId, file, elementId) =>
		http(
			`/api/element?projectId=${encodeURIComponent(projectId)}&file=${encodeURIComponent(file)}&elementId=${encodeURIComponent(elementId)}`
		),
	editText: (projectId, file, elementId, text, baseHash) =>
		http('/api/edit-text', { method: 'POST', body: JSON.stringify({ projectId, file, elementId, text, baseHash }) }),
	styleTargets: (projectId, file, elementId) =>
		http(
			`/api/style-targets?projectId=${encodeURIComponent(projectId)}&file=${encodeURIComponent(file)}&elementId=${encodeURIComponent(elementId)}`
		),
	editElement: (projectId, file, elementId, edit, baseHash) =>
		http('/api/edit-element', { method: 'POST', body: JSON.stringify({ projectId, file, elementId, edit, baseHash }) }),
	setAssetMode: (mode) => http('/api/asset-mode', { method: 'POST', body: JSON.stringify({ mode }) }),
	log: (message) => console.info('[kiln]', message)
};

export function previewApi(): PreviewApi {
	return isTauri() ? tauriApi : devserverApi;
}
