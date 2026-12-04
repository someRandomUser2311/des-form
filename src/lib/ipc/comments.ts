/**
 * Comments on elements for the agent (requirements §6.5), and element
 * screenshots sent with them. Errors keep their backend `kind`.
 */
import { isTauri } from '@tauri-apps/api/core';
import { commands, type CommentInput_Deserialize, type CommentStatus, type Comment_Serialize, type NewComment_Deserialize, type SnapRect } from './bindings';
import { IpcError } from './projects.ts';

export type { CommentStatus, SnapRect };
export type Comment = Comment_Serialize;
export type NewComment = NewComment_Deserialize;
export type CommentInput = CommentInput_Deserialize;

function toError(e: unknown): IpcError {
	if (e instanceof IpcError) return e;
	if (e instanceof Error) return new IpcError(e.message, 'internal');
	if (e && typeof e === 'object' && 'message' in e) {
		const o = e as { message: unknown; kind?: unknown };
		return new IpcError(String(o.message), typeof o.kind === 'string' ? o.kind : 'internal');
	}
	return new IpcError(String(e), 'internal');
}

async function call<T>(f: () => Promise<T>): Promise<T> {
	if (!isTauri()) throw new IpcError('Comments need the Kiln app (this is a plain browser).', 'internal');
	try {
		return await f();
	} catch (e) {
		throw toError(e);
	}
}

/** The project's comments, with their elements found again in the current files. */
export const listComments = (projectId: string) => call(() => commands.commentsList(projectId));
export const addComment = (projectId: string, comment: NewComment) => call(() => commands.commentAdd(projectId, comment));
export const updateComment = (id: string, patch: { body?: string; status?: 'open' | 'resolved' }) =>
	call(() => commands.commentUpdate(id, patch.body ?? null, patch.status ?? null));
export const deleteComment = (id: string) => call(() => commands.commentDelete(id));

/** A PNG data URL of part of the window, or null where it can't be taken. */
export async function snapshot(rect: SnapRect): Promise<string | null> {
	if (!isTauri()) return null;
	try {
		return await commands.previewSnapshot(rect);
	} catch {
		return null;
	}
}
