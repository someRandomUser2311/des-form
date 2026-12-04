import type { Comment } from '#lib/ipc/comments.ts';
import type { Comments } from './comments.svelte.ts';

/** What the Inspector needs for comments (the Studio provides it). */
export interface CommentHooks {
	comments: Comments;
	/** The agent is busy. */
	running: boolean;
	/** Open the popover to comment on these elements. */
	onComment: (ids: string[]) => void;
	onSelect: (c: Comment) => void;
	onAttach: (ids: string[]) => void;
	onSend: (ids: string[]) => void;
}
