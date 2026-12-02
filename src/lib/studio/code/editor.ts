/**
 * CodeMirror setup for the code view: language by file kind and a theme built
 * from the app's CSS variables (so light/dark follow the app).
 */
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json } from '@codemirror/lang-json';
import { markdown } from '@codemirror/lang-markdown';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import type { FileKind } from '#lib/ipc/projects.ts';

export function languageFor(kind: FileKind): Extension {
	switch (kind) {
		case 'html':
		case 'svg':
			return html();
		case 'css':
			return css();
		case 'js':
			return javascript();
		case 'json':
			return json();
		case 'markdown':
			return markdown();
		default:
			return [];
	}
}

/** File kinds the code view can open. */
export const EDITABLE: ReadonlySet<FileKind> = new Set(['html', 'css', 'js', 'json', 'svg', 'markdown', 'text']);

export const kilnTheme = EditorView.theme({
	'&': {
		height: '100%',
		fontSize: '12.5px',
		backgroundColor: 'var(--code-bg)',
		color: 'var(--text)'
	},
	'.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.6' },
	'.cm-content': { caretColor: 'var(--accent)', padding: '10px 0' },
	'.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--accent)', borderLeftWidth: '2px' },
	'&.cm-focused': { outline: 'none' },
	'&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection': {
		backgroundColor: 'var(--accent-soft) !important'
	},
	'.cm-gutters': {
		backgroundColor: 'var(--code-bg)',
		color: 'var(--text-3)',
		border: 'none',
		borderRight: '1px solid var(--border)'
	},
	'.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--text)' },
	'.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--accent) 5%, transparent)' },
	'.cm-matchingBracket': { backgroundColor: 'var(--accent-soft)', outline: 'none' },
	'.cm-searchMatch': { backgroundColor: 'color-mix(in srgb, var(--warning) 25%, transparent)' },
	'.cm-panels': { backgroundColor: 'var(--surface)', color: 'var(--text)', borderColor: 'var(--border)' },
	'.cm-tooltip': { backgroundColor: 'var(--surface)', border: '1px solid var(--border)', color: 'var(--text)' },
	'.cm-foldPlaceholder': { backgroundColor: 'var(--surface-2)', border: 'none', color: 'var(--text-3)' }
});

const highlight = HighlightStyle.define([
	{ tag: [t.comment, t.meta], color: 'var(--text-3)', fontStyle: 'italic' },
	{ tag: [t.keyword, t.operatorKeyword, t.modifier], color: 'var(--syn-keyword)' },
	{ tag: [t.tagName, t.typeName, t.className], color: 'var(--syn-tag)' },
	{ tag: [t.attributeName, t.propertyName], color: 'var(--syn-attr)' },
	{ tag: [t.string, t.special(t.string), t.attributeValue], color: 'var(--syn-string)' },
	{ tag: [t.number, t.bool, t.null, t.unit, t.color, t.atom], color: 'var(--syn-number)' },
	{ tag: [t.variableName, t.definition(t.variableName)], color: 'var(--text)' },
	{ tag: [t.function(t.variableName), t.function(t.propertyName)], color: 'var(--syn-fn)' },
	{ tag: [t.angleBracket, t.punctuation, t.bracket], color: 'var(--text-3)' },
	{ tag: t.heading, fontWeight: '600', color: 'var(--syn-tag)' },
	{ tag: t.link, color: 'var(--accent)', textDecoration: 'underline' },
	{ tag: t.invalid, color: 'var(--danger)' }
]);

export const kilnHighlight = syntaxHighlighting(highlight);
