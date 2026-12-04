/** History: a project's revisions, diffs between them, checkpoints, restore and export. */
import { commands, type ElementDiff, type ElementMark, type ExportOutcome, type RevisionExport } from './bindings';
import { call } from './projects.ts';
import type { HistoryState } from './projects.ts';

export type { ElementDiff, ElementMark, ExportOutcome, RevisionExport };

export type RevisionSource = 'create' | 'import' | 'manual' | 'code' | 'agent' | 'external' | 'restore';

export interface Revision {
	id: string;
	projectId: string;
	parentId: string | null;
	seq: number;
	source: RevisionSource;
	label: string;
	checkpoint: string | null;
	note: string | null;
	runId: string | null;
	filesAdded: number;
	filesChanged: number;
	filesRemoved: number;
	paths: string[];
	createdAt: number;
}

export interface RevisionBrief {
	run: { prompt: string; model: string; provider: string } | null;
	comments: { n: number; body: string; status: string }[];
}

export type LineKind = 'context' | 'add' | 'del' | 'hunk';
export interface DiffLine {
	kind: LineKind;
	old: number | null;
	new: number | null;
	text: string;
}
export interface FileDiff {
	path: string;
	status: 'added' | 'removed' | 'changed';
	added: number;
	removed: number;
	binary: boolean;
	truncated: boolean;
	lines: DiffLine[];
}

export const listRevisions = (id: string) =>
	call(async () => (await commands.historyList(id)) as unknown as { revisions: Revision[]; head: string | null });
export const revisionBrief = (id: string, revisionId: string) =>
	call(async () => (await commands.historyBrief(id, revisionId)) as unknown as RevisionBrief);
export const revisionDiff = (id: string, from: string | null, to: string) =>
	call(async () => (await commands.historyDiff(id, from, to)) as unknown as FileDiff[]);
export const revisionMarks = (id: string, from: string, to: string, file: string) => call(() => commands.historyMarks(id, from, to, file));
export const createCheckpoint = (id: string, revisionId: string | null, name: string, note: string | null) =>
	call(async () => (await commands.historyCheckpoint(id, revisionId, name, note)) as unknown as Revision);
export const restoreRevision = (id: string, revisionId: string, checkpointFirst: boolean) =>
	call(async () => (await commands.historyRestore(id, revisionId, checkpointFirst)) as unknown as { history: HistoryState; changed: string[] });
export const exportRevision = (id: string, revisionId: string, format: RevisionExport, path: string) =>
	call(() => commands.historyExport(id, revisionId, format, path));
