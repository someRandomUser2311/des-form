/**
 * Project list and design systems shared by Home, Projects and the sidebar.
 * Pages call `refresh()` on mount; mutations refresh it themselves.
 */
import { isTauri } from '@tauri-apps/api/core';
import { listDesignSystems, listProjects, type DesignSystem, type ProjectInfo } from '#lib/ipc/projects.ts';

class ProjectsStore {
	items = $state<ProjectInfo[]>([]);
	systems = $state<DesignSystem[]>([]);
	defaultSystem = $state('editorial');
	/** Projects using each design system. */
	used = $state<Record<string, number>>({});
	loaded = $state(false);
	error = $state<string | null>(null);
	#systemsLoaded = false;

	async refresh(): Promise<void> {
		if (!isTauri()) {
			this.loaded = true;
			return;
		}
		try {
			const [items] = await Promise.all([listProjects(), this.#loadSystems()]);
			this.items = items;
			this.error = null;
		} catch (e) {
			this.error = (e as Error).message;
		} finally {
			this.loaded = true;
		}
	}

	async #loadSystems(force = false) {
		if (this.#systemsLoaded && !force) return;
		const ds = await listDesignSystems();
		this.systems = ds.items;
		this.defaultSystem = ds.defaultId;
		this.used = (ds.used ?? {}) as Record<string, number>;
		this.#systemsLoaded = true;
	}

	reloadSystems = () => this.#loadSystems(true);

	system(id: string | null | undefined): DesignSystem | undefined {
		return this.systems.find((d) => d.id === id);
	}

	/** Update one row in place after a rename etc. */
	upsert(info: ProjectInfo) {
		const i = this.items.findIndex((p) => p.project.id === info.project.id);
		if (i < 0) this.items = [info, ...this.items];
		else this.items[i] = info;
	}

	remove(id: string) {
		this.items = this.items.filter((p) => p.project.id !== id);
	}
}

export const projects = new ProjectsStore();
