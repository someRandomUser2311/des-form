/**
 * Projects, files, history, design systems and exports. Errors keep their
 * backend `kind` (`notFound`, `invalid`, `conflict`, `internal`).
 */
import { isTauri } from '@tauri-apps/api/core';
import {
	commands,
	events,
	type ChatRow as ChatRow_,
	type DesignSystem_Serialize,
	type DesignSystems_Serialize,
	type ExportEngines_Serialize,
	type ExportOutcome as ExportOutcome_,
	type PdfEngine,
	type PdfLayout,
	type PdfOptions,
	type PngOptions,
	type PngTarget,
	type FileKind,
	type FileText as FileText_,
	type HistoryChange_Serialize,
	type HistoryState_Serialize,
	type NewProject_Deserialize,
	type OpenedProject_Serialize,
	type ProjectFile as ProjectFile_,
	type ProjectInfo_Serialize,
	type ProjectKind,
	type ProjectRow_Serialize,
	type RevisionRow_Serialize,
	type SavedFile as SavedFile_
} from './bindings';

export type { FileKind, ProjectKind };
export type ProjectRow = ProjectRow_Serialize;
export type ProjectInfo = ProjectInfo_Serialize;
export type NewProject = NewProject_Deserialize;
export type OpenedProject = OpenedProject_Serialize;
export type ProjectFile = ProjectFile_;
export type FileText = FileText_;
export type SavedFile = SavedFile_;
export type HistoryState = HistoryState_Serialize;
export type HistoryChange = HistoryChange_Serialize;
export type RevisionRow = RevisionRow_Serialize;
export type DesignSystem = DesignSystem_Serialize;
export type DesignSystems = DesignSystems_Serialize;
export type ExportOutcome = ExportOutcome_;
export type ExportEngines = ExportEngines_Serialize;
export type { PdfEngine, PdfLayout, PdfOptions, PngOptions, PngTarget };
export type ChatRow = ChatRow_;

export class IpcError extends Error {
	constructor(
		message: string,
		readonly kind: string
	) {
		super(message);
	}
}

function toError(e: unknown): IpcError {
	if (e instanceof IpcError) return e;
	if (e instanceof Error) return new IpcError(e.message, 'internal');
	if (e && typeof e === 'object' && 'message' in e) {
		const o = e as { message: unknown; kind?: unknown };
		return new IpcError(String(o.message), typeof o.kind === 'string' ? o.kind : 'internal');
	}
	return new IpcError(String(e), 'internal');
}

export async function call<T>(f: () => Promise<T>): Promise<T> {
	if (!isTauri()) throw new IpcError('Projects need the Kiln app (this is a plain browser).', 'internal');
	try {
		return await f();
	} catch (e) {
		throw toError(e);
	}
}

export const listProjects = () => call(() => commands.listProjects());
export const getProject = (id: string) => call(() => commands.getProject(id));
export const createProject = (input: NewProject) => call(() => commands.createProject(input));
export const importProject = (path: string) => call(() => commands.importProject(path));
export const renameProject = (id: string, name: string) => call(() => commands.renameProject(id, name));
export const duplicateProject = (id: string) => call(() => commands.duplicateProject(id));
export const trashProject = (id: string) => call(() => commands.trashProject(id));
export const revealProject = (id: string) => call(() => commands.revealProject(id));
export const revealPath = (path: string) => call(() => commands.revealPath(path));
export const openProject = (id: string) => call(() => commands.openProject(id));
export const closeProject = (id: string) => call(() => commands.closeProject(id));
export const projectFiles = (id: string) => call(() => commands.projectFiles(id));
export const readFile = (id: string, path: string) => call(() => commands.readProjectFile(id, path));
export const writeFile = (id: string, path: string, text: string, baseHash: string | null) =>
	call(() => commands.writeProjectFile(id, path, text, baseHash));
export const projectHistory = (id: string) => call(() => commands.projectHistory(id));
export const undo = (id: string) => call(() => commands.undoProject(id));
export const redo = (id: string) => call(() => commands.redoProject(id));
export const listDesignSystems = () => call(() => commands.listDesignSystems());
export const setDefaultDesignSystem = (id: string) => call(() => commands.setDefaultDesignSystem(id));
export const exportHtml = (id: string, path: string) => call(() => commands.exportProjectHtml(id, path));
export const exportZip = (id: string, path: string) => call(() => commands.exportProjectZip(id, path));
export const exportEngines = () => call(() => commands.exportEngines());
export const exportPdf = (id: string, path: string, options: PdfOptions) => call(() => commands.exportProjectPdf(id, path, options));
export const exportPng = (id: string, path: string, options: PngOptions) => call(() => commands.exportProjectPng(id, path, options));

/** Files of a project changed outside Kiln (`paths` empty: anything may have). */
export function onProjectChanged(cb: (projectId: string, paths: string[]) => void): Promise<() => void> {
	if (!isTauri()) return Promise.resolve(() => {});
	return events.projectChanged.listen((e) => cb(e.payload.projectId, e.payload.paths));
}

/** A revision was recorded in the background (code-view saves, outside edits). */
export function onHistoryChanged(cb: (projectId: string, history: HistoryState) => void): Promise<() => void> {
	if (!isTauri()) return Promise.resolve(() => {});
	return events.projectHistoryChanged.listen((e) => cb(e.payload.projectId, e.payload.history as HistoryState));
}

/** Native folder picker; null when cancelled or outside the app. */
export async function pickFolder(title: string): Promise<string | null> {
	if (!isTauri()) return null;
	const { open } = await import('@tauri-apps/plugin-dialog');
	const dir = await open({ directory: true, multiple: false, title });
	return typeof dir === 'string' ? dir : null;
}

/** Native save dialog; null when cancelled. */
export async function pickSavePath(defaultPath: string, name: string, extensions: string[]): Promise<string | null> {
	if (!isTauri()) return null;
	const { save } = await import('@tauri-apps/plugin-dialog');
	return save({ defaultPath, filters: [{ name, extensions }] });
}
