/**
 * Usage log, soft limit, retention and storage (M14).
 */
import {
	commands,
	type Budget,
	type BudgetStatus_Serialize,
	type CleanResult,
	type StorageReport,
	type UsageEntry_Serialize,
	type UsageQuery_Deserialize,
	type UsageSettings_Serialize
} from './bindings';
import { call } from './projects.ts';

export type { Budget, CleanResult, StorageReport };
export type UsageEntry = UsageEntry_Serialize;
export type UsageQuery = UsageQuery_Deserialize;
export type UsageSettings = UsageSettings_Serialize;
export type BudgetStatus = BudgetStatus_Serialize;

export const usageEntries = (days: number) => call(() => commands.usageEntries(days));
export const exportUsageCsv = (query: UsageQuery, path: string) => call(() => commands.usageExportCsv(query, path));
export const clearUsage = () => call(() => commands.usageClear());
export const usageSettings = () => call(() => commands.usageSettings());
export const setUsageSettings = (s: UsageSettings) => call(() => commands.usageSetSettings(s));
export const budgetStatus = () => call(() => commands.usageBudgetStatus());
export const storageReport = () => call(() => commands.storageReport());
export const storageClean = () => call(() => commands.storageClean());
export const storageReveal = (which: 'projects' | 'app') => call(() => commands.storageReveal(which));

/** What the soft-limit form starts from when none is set. */
export const DEFAULT_BUDGET: Budget = { limitUsd: 40, perProject: false, warnPct: 80 };
