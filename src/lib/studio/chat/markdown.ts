/** Assistant replies as sanitised HTML. */
import DOMPurify from 'dompurify';
import { marked } from 'marked';

marked.setOptions({ gfm: true, breaks: false });

export function renderMarkdown(text: string): string {
	const html = marked.parse(text, { async: false });
	return DOMPurify.sanitize(html, {
		FORBID_TAGS: ['style', 'img', 'iframe', 'form', 'input'],
		FORBID_ATTR: ['style']
	});
}
