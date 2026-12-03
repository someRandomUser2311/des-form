/**
 * Agent runs in a project's chat. `agentSend` streams `ChatEvent`s while the
 * run goes and resolves with the finished run.
 */
import { Channel, isTauri } from '@tauri-apps/api/core';
import {
	commands,
	type AgentEvent_Serialize,
	type ChatEvent_Deserialize,
	type ChatEvent_Serialize,
	type MessageRow_Serialize,
	type ModelRow_Serialize,
	type RunRow_Serialize,
	type RunStatus,
	type SendRequest_Deserialize,
	type ToolCallRow_Serialize,
	type ToolStatus,
	type Transcript_Serialize
} from './bindings';
import { IpcError, type HistoryChange } from './projects.ts';

export type { RunStatus, ToolStatus };
export type ChatEvent = ChatEvent_Serialize;
export type AgentEvent = AgentEvent_Serialize;
export type MessageRow = MessageRow_Serialize;
export type RunRow = RunRow_Serialize;
export type ToolCallRow = ToolCallRow_Serialize;
export type Transcript = Transcript_Serialize;
export type ModelRow = ModelRow_Serialize;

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
	if (!isTauri()) throw new IpcError('The agent needs the Kiln app (this is a plain browser).', 'internal');
	try {
		return await f();
	} catch (e) {
		throw toError(e);
	}
}

export type SendRequest = SendRequest_Deserialize;

export function agentSend(projectId: string, request: SendRequest, onEvent: (e: ChatEvent) => void): Promise<RunRow> {
	return call(() => {
		// The channel carries what the backend serialised.
		const ch = new Channel<ChatEvent_Deserialize>();
		ch.onmessage = (e) => onEvent(e as unknown as ChatEvent);
		return commands.agentSend(projectId, request, ch);
	});
}

export const agentCancel = (projectId: string) => call(() => commands.agentCancel(projectId));
export const chatTranscript = (projectId: string) => call(() => commands.chatTranscript(projectId));
export const undoRun = (runId: string): Promise<HistoryChange> => call(() => commands.undoRun(runId));
export const continuePrompt = () => call(() => commands.continuePrompt());

export { call as ipcCall };
