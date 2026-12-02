export type ToastKind = 'info' | 'success' | 'error';

export interface Toast {
	id: number;
	text: string;
	kind: ToastKind;
}

class Toasts {
	items = $state<Toast[]>([]);
	#next = 1;

	show(text: string, kind: ToastKind = 'info', ms = kind === 'error' ? 6000 : 3000) {
		const id = this.#next++;
		this.items = [...this.items, { id, text, kind }];
		setTimeout(() => this.dismiss(id), ms);
	}

	dismiss(id: number) {
		this.items = this.items.filter((t) => t.id !== id);
	}
}

export const toasts = new Toasts();
