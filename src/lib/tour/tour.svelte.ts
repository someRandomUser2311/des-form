import { parseSeen, TIPS_KEY, TOURS, TOURS_KEY, type Tour, type TourId } from './tours.ts';

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}
function write(key: string, value: string | null) {
	try {
		if (value === null) localStorage.removeItem(key);
		else localStorage.setItem(key, value);
	} catch {
		// storage unavailable: the choice holds for this session
	}
}

/** Running tour, tours already seen, and the tooltip preference. */
class Help {
	active = $state<Tour | null>(null);
	index = $state(0);
	seen = $state<TourId[]>([]);
	tips = $state(true);
	private queued: TourId | null = null;
	private loaded = false;

	load() {
		if (this.loaded) return;
		this.loaded = true;
		this.seen = parseSeen(read(TOURS_KEY));
		this.tips = read(TIPS_KEY) !== 'off';
	}

	start(id: TourId) {
		this.load();
		this.active = TOURS[id];
		this.index = 0;
	}

	/** Start a tour once its screen has opened (the caller navigates there). */
	queue(id: TourId) {
		this.queued = id;
	}

	/** Called by a screen once it has rendered: starts its tour if it was
	 * asked for, or the first time the screen opens. */
	maybeStart(id: TourId) {
		this.load();
		if (this.queued === id) {
			this.queued = null;
			return this.start(id);
		}
		const w = globalThis as { __kilnSelftest?: boolean };
		if (this.active || this.seen.includes(id) || w.__kilnSelftest) return;
		this.start(id);
	}

	/** Leave the tour; it counts as seen either way. */
	end() {
		const t = this.active;
		this.active = null;
		this.index = 0;
		if (t && !this.seen.includes(t.id)) {
			this.seen = [...this.seen, t.id];
			write(TOURS_KEY, JSON.stringify({ seen: this.seen }));
		}
	}

	/** The app moved away mid-tour: stop without marking it seen. */
	abandon() {
		this.active = null;
		this.index = 0;
	}

	/** Show every tour again on its next visit. */
	resetTours() {
		this.seen = [];
		write(TOURS_KEY, null);
	}

	setTips(on: boolean) {
		this.tips = on;
		write(TIPS_KEY, on ? null : 'off');
	}
}

export const help = new Help();
