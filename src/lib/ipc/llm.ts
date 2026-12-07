/**
 * Providers, models, chat and usage commands. API keys go from the form straight
 * to `saveProvider` and are never read back: rows only carry a 4-character hint.
 */
import { Channel, isTauri } from '@tauri-apps/api/core';
import {
	commands,
	type AppSettings_Serialize,
	type ChatResult_Serialize,
	type Check_Deserialize,
	type Check_Serialize,
	type CheckKind,
	type Completion_Serialize,
	type Message_Deserialize,
	type ModelPatch_Deserialize,
	type ModelRow_Serialize,
	type ProviderError,
	type ProviderInput_Deserialize,
	type ProviderKind,
	type ProviderRow_Serialize,
	type StreamEvent_Deserialize,
	type StreamEvent_Serialize,
	type TestOutcome_Serialize,
	type TokenParam,
	type UsageFilter_Deserialize,
	type UsageRow_Serialize
} from './bindings';

export type { CheckKind, ProviderError, ProviderKind, TokenParam };
export type AppSettings = AppSettings_Serialize;
export type ProviderRow = ProviderRow_Serialize;
export type ProviderInput = ProviderInput_Deserialize;
export type ModelRow = ModelRow_Serialize;
export type ModelPatch = ModelPatch_Deserialize;
export type Check = Check_Serialize;
export type TestOutcome = TestOutcome_Serialize;
export type ChatMessage = Message_Deserialize;
export type StreamEvent = StreamEvent_Serialize;
export type ChatResult = ChatResult_Serialize;
export type Completion = Completion_Serialize;
export type UsageRow = UsageRow_Serialize;
export type UsageFilter = UsageFilter_Deserialize;

/** Normalise IPC errors (`{ kind, message }`) to an Error. */
export function toError(e: unknown): Error {
	if (e instanceof Error) return e;
	if (e && typeof e === 'object' && 'message' in e) return new Error(String((e as { message: unknown }).message));
	return new Error(String(e));
}

async function call<T>(f: () => Promise<T>): Promise<T> {
	if (!isTauri()) throw new Error('Providers need the Kiln app (this is a plain browser).');
	try {
		return await f();
	} catch (e) {
		throw toError(e);
	}
}

export const inApp = () => isTauri();

export const listProviders = () => call(() => commands.listProviders());
export const saveProvider = (input: ProviderInput) => call(() => commands.saveProvider(input));
export const deleteProvider = (id: string) => call(() => commands.deleteProvider(id));
export const listModels = (providerId: string | null = null) => call(() => commands.listModels(providerId));
export const refreshModels = (providerId: string) => call(() => commands.refreshModels(providerId));
export const addModel = (providerId: string, name: string) => call(() => commands.addModel(providerId, name));
export const updateModel = (id: string, patch: ModelPatch) => call(() => commands.updateModel(id, patch));
export const deleteModel = (id: string) => call(() => commands.deleteModel(id));
export const appSettings = () => call(() => commands.appSettings());
export const setSecretsDir = (dir: string | null) => call(() => commands.setSecretsDir(dir));
export const setDefaultModel = (id: string | null) => call(() => commands.setDefaultModel(id));
export const setOnboarded = (done: boolean) => call(() => commands.setOnboarded(done));
export const usageRecent = (filter: UsageFilter = {}) => call(() => commands.usageRecent(filter));
export const cancelCall = (requestId: string) => call(() => commands.chatCancel(requestId));

/** Run the connection test; `onCheck` fires as each check finishes. */
export function testProvider(id: string, model: string | null, onCheck: (c: Check) => void): Promise<TestOutcome> {
	return call(() => {
		// The generated binding types the channel with the input-side shape; the
		// values are the serialized ones.
		const ch = new Channel<Check_Deserialize>();
		ch.onmessage = (c) => onCheck(c as Check);
		return commands.testProvider(id, model, ch);
	});
}

export const cancelTest = (providerId: string) => cancelCall(`test:${providerId}`);

/** Stream a chat reply; cancel with `cancelCall(requestId)`. */
export function chatSend(
	requestId: string,
	modelId: string,
	messages: ChatMessage[],
	onEvent: (e: StreamEvent) => void
): Promise<ChatResult> {
	return call(() => {
		const ch = new Channel<StreamEvent_Deserialize>();
		ch.onmessage = (e) => onEvent(e as StreamEvent);
		return commands.chatSend(requestId, modelId, messages, ch);
	});
}
