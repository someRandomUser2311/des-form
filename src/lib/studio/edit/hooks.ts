import type { EditResult, ElementEdit } from '#lib/ipc/preview.ts';
import type { Token } from './tokens.ts';

/** What the Inspector needs to edit the selected element (the Studio provides it). */
export interface EditHooks {
	tokens: Token[];
	dsName: string | null;
	/** Project files, offered when replacing an image or link. */
	files: { path: string }[];
	/** Show a style change before it's written; `null` takes it back. */
	onLive: (selector: string, prop: string, value: string | null) => void;
	onEdit: (id: string, edit: ElementEdit) => Promise<EditResult | null>;
	onEditText: (id: string) => void;
	/** Manual edits made in this session. */
	count: number;
	canUndo: boolean;
	onUndo: () => void;
}
