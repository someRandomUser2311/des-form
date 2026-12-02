import { isTauri } from '@tauri-apps/api/core';
import { commands, type AppInfo } from './bindings';

export type { AppInfo };

/** App/build info from the Rust side; null when running in a plain browser (vite dev, tests). */
export async function appInfo(): Promise<AppInfo | null> {
	if (!isTauri()) return null;
	return commands.appInfo();
}
