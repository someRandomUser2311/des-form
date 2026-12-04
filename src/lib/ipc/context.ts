/**
 * The chat's context: the meter, compaction and its undo, agent settings and
 * the chat's usage.
 */
import {
	commands,
	type AgentSettings_Serialize,
	type ChatUsageInfo_Serialize,
	type CompactionRow_Serialize,
	type ContextInfo_Serialize,
	type ContextParts,
	type ContextRequest_Deserialize,
	type RoleShare,
	type UndoCheck
} from './bindings.ts';
import { ipcCall as call } from './agent.ts';

export type AgentSettings = AgentSettings_Serialize;
export type ChatUsageInfo = ChatUsageInfo_Serialize;
export type CompactionRow = CompactionRow_Serialize;
export type ContextInfo = ContextInfo_Serialize;
export type ContextRequest = ContextRequest_Deserialize;
export type { ContextParts, RoleShare, UndoCheck };

export const chatContext = (projectId: string, request: ContextRequest) => call(() => commands.chatContext(projectId, request));
export const compactChat = (projectId: string) => call(() => commands.compactChat(projectId));
export const undoCompaction = (projectId: string, compactionId: string) => call(() => commands.undoCompaction(projectId, compactionId));
export const chatUsage = (projectId: string) => call(() => commands.chatUsage(projectId));
export const agentSettings = () => call(() => commands.agentSettings());
export const setAgentSettings = (settings: AgentSettings) => call(() => commands.setAgentSettings(settings));
