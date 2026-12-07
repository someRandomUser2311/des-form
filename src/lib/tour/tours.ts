/**
 * Guided tours: a spotlight on one control at a time with a short note.
 * Targets are `[data-tour="…"]` attributes; a step whose target isn't on
 * screen (a hidden panel, an empty list) is skipped.
 */

import type { Side } from '#lib/ui/placement.ts';

export type TourId = 'app' | 'studio' | 'animate';

export interface TourStep {
	/** `data-tour` value of the element to highlight; none = a centred card. */
	target?: string;
	title: string;
	body: string;
	side?: Side;
}

export interface Tour {
	id: TourId;
	title: string;
	/** The tour ends if the app leaves this route (prefix match; "/" exact). */
	route: string;
	steps: TourStep[];
}

export const TOURS: Record<TourId, Tour> = {
	app: {
		id: 'app',
		title: 'Kiln tour',
		route: '/',
		steps: [
			{
				title: 'Welcome to Kiln',
				body: 'Kiln turns a short brief into a real page you own: plain HTML, CSS and JS in a folder on your disk. This tour takes about a minute. Use ← → to move and Esc to leave.'
			},
			{
				target: 'home.brief',
				title: 'Start with a brief',
				body: 'Describe what you want in a sentence or two, then press ⌘↵. The Design lead model drafts it in a new project.',
				side: 'bottom'
			},
			{
				target: 'home.types',
				title: 'Pick a type',
				body: 'Landing page, app screen, slide deck and more. The type chooses the starter files and the guidance the agent follows.'
			},
			{
				target: 'home.ds',
				title: 'Choose a design system',
				body: 'Colours, type and components the agent must stick to. The default is used when you don’t pick one.',
				side: 'top'
			},
			{
				target: 'home.examples',
				title: 'Not sure where to start?',
				body: 'Click an example to fill in the brief and type, then edit it to taste.',
				side: 'top'
			},
			{
				target: 'nav.projects',
				title: 'Projects',
				body: 'Every design is a folder in ~/Documents/Kiln Projects. Open, rename, duplicate, export or move them to the Trash here.',
				side: 'right'
			},
			{
				target: 'nav.design-systems',
				title: 'Design systems',
				body: 'Browse the bundled systems and see their tokens and components.',
				side: 'right'
			},
			{
				target: 'nav.library',
				title: 'Skills & templates',
				body: 'Starting points and craft guides the agent can use.',
				side: 'right'
			},
			{
				target: 'nav.usage',
				title: 'Usage',
				body: 'Tokens, requests and estimated cost for every model call, by day, model and role. Prompts and replies are never logged.',
				side: 'right'
			},
			{
				target: 'nav.roles',
				title: 'Model roles',
				body: 'Kiln uses up to five models: a Design lead for big changes, an Editor for small ones, plus Vision, Motion and Utility. Set them in Settings → Model roles.',
				side: 'right'
			},
			{
				target: 'nav.settings',
				title: 'Settings',
				body: 'Add your providers and keys (saved encrypted on this Mac), tune models and prices, agent limits, compaction and preview privacy.',
				side: 'right'
			},
			{
				target: 'nav.help',
				title: 'Help is always here',
				body: 'Replay this tour or the Studio tour, and turn tooltips on or off. Hover any button for a short tip about what it does.',
				side: 'right'
			}
		]
	},
	studio: {
		id: 'studio',
		title: 'Studio tour',
		route: '/studio/',
		steps: [
			{
				title: 'The Studio',
				body: 'Chat with the agent on the left, see the live page on the right. Everything you or the agent changes is saved to the project folder and can be undone.'
			},
			{
				target: 'studio.chat',
				title: 'The chat',
				body: 'Each reply shows the files the agent read and wrote, which model answered and what it cost. Every run is one step you can undo.',
				side: 'right'
			},
			{
				target: 'studio.composer',
				title: 'Describe a change',
				body: 'Type what to change and press ↵. Select elements in the preview first to point the agent at them, or paste and drop screenshots.',
				side: 'top'
			},
			{
				target: 'studio.roles',
				title: 'Who handles it',
				body: 'Auto sends big changes to the Design lead and small, scoped ones to the Editor, and says why. Pin a role or a specific model, or plan with the lead and apply with the Editor.',
				side: 'top'
			},
			{
				target: 'studio.meter',
				title: 'Context meter',
				body: 'How full the model’s context window will be for the next message. Amber at 70%, red at 90%. Click it for a breakdown and Compact now; older turns are summarised automatically at 85%.',
				side: 'bottom'
			},
			{
				target: 'studio.usage',
				title: 'Usage for this chat',
				body: 'Tokens, requests, retries and estimated cost for this chat, by role and request.',
				side: 'bottom'
			},
			{
				target: 'studio.canvas',
				title: 'Live preview',
				body: 'The real page, refreshed as files change. Hover to inspect an element, click to select it for the chat, double-click text to edit it in place.',
				side: 'left'
			},
			{
				target: 'studio.tools',
				title: 'Tools and zoom',
				body: 'Select (V) inspects and selects elements; Comment (C) pins a note on an element or selected text for the agent; Interact (H) lets you use the page like a visitor. The zoom menu sets the scale and page width.',
				side: 'top'
			},
			{
				target: 'studio.inspector',
				title: 'Inspector and Layers',
				body: 'The selected element’s path, source line, HTML and styles. ⇧-click picks several; ↵ and ⇧↵ move to a child or the parent, ⇥ to a sibling. Layers shows the whole page as a tree, and Comments lists your notes: send one, some or all to the agent. Hide it with I.',
				side: 'left'
			},
			{
				target: 'studio.viewport',
				title: 'Device widths',
				body: 'Preview at desktop, tablet and phone widths.',
				side: 'bottom'
			},
			{
				target: 'studio.view',
				title: 'Preview, Split, Code',
				body: 'Show the page, the code, or both side by side. Code edits save as you type and the preview follows.',
				side: 'bottom'
			},
			{
				target: 'studio.history',
				title: 'Undo and redo',
				body: '⌘Z and ⇧⌘Z step through every edit, whether you or the agent made it.',
				side: 'bottom'
			},
			{
				target: 'studio.export',
				title: 'Export',
				body: 'Save the design as one self-contained HTML file or a ZIP of the folder.',
				side: 'bottom'
			},
			{
				target: 'studio.help',
				title: 'Replay any time',
				body: 'This button starts the Studio tour again. Hover any control for a tip.',
				side: 'bottom'
			}
		]
	},
	animate: {
		id: 'animate',
		title: 'Animate tour',
		route: '/studio/',
		steps: [
			{
				title: 'Animate mode',
				body: "Every animation lives in motion.json. Kiln turns it into plain CSS and Web Animations code (motion.css, motion.js), and the timeline plays exactly that code, so what you scrub is what ships."
			},
			{
				target: 'animate.timeline',
				title: 'Scenes and the timeline',
				body: 'One scene per trigger: page load, scroll, hover, press… Drag a bar to change its delay, a diamond to retime it, and the ruler to scrub. Space plays and pauses.',
				side: 'top'
			},
			{
				target: 'animate.inspector',
				title: 'Timing, easing and presets',
				body: 'Click a track or an element to edit its trigger, duration, easing curve or spring, stagger and keyframes, or apply one of the presets. Every change regenerates the code.',
				side: 'left'
			},
			{
				target: 'studio.animate',
				title: 'Back to Design',
				body: 'Switch back to Design to see the page with its real motion code running.',
				side: 'bottom'
			}
		]
	}
};

export const TOURS_KEY = 'kiln.tours.v1';
export const TIPS_KEY = 'kiln.tips';

/** Tours already finished or skipped, from storage. */
export function parseSeen(raw: string | null): TourId[] {
	try {
		const v = JSON.parse(raw ?? '{}') as { seen?: unknown };
		return Array.isArray(v.seen) ? v.seen.filter((x): x is TourId => x === 'app' || x === 'studio' || x === 'animate') : [];
	} catch {
		return [];
	}
}

/** Whether `pathname` is still within the tour's route. */
export function onRoute(tour: Tour, pathname: string): boolean {
	return tour.route === '/' ? pathname === '/' || pathname === '' : pathname.startsWith(tour.route);
}
