// @ts-check
/**
 * Kiln preview bridge. Injected as the first script of every previewed page.
 *
 * It waits for one handshake from the parent window carrying a MessagePort, then
 * reports hover, clicks, rects and scroll over that port, answers inspect
 * requests, forwards navigation keys and runs inline text edits. It adds
 * nothing to the DOM: overlays are drawn by the parent. Elements the page's own
 * script created (no data-od-id) get session ids `r1`, `r2`… kept only here.
 * Message shapes: src/lib/bridge/protocol.ts.
 */
(() => {
	/** @typedef {import('../../../src/lib/bridge/protocol').ToBridge} ToBridge */
	/** @typedef {import('../../../src/lib/bridge/protocol').FromBridge} FromBridge */
	/** @typedef {import('../../../src/lib/bridge/protocol').Rect} Rect */
	/** @typedef {import('../../../src/lib/bridge/protocol').RuntimeInfo} RuntimeInfo */

	const INSPECT_PROPS = [
		'display', 'position', 'box-sizing', 'width', 'height', 'margin', 'padding', 'gap', 'flex-direction',
		'justify-content', 'align-items', 'grid-template-columns', 'font-family', 'font-size', 'font-weight',
		'line-height', 'letter-spacing', 'text-align', 'color', 'background-color', 'background-image', 'border',
		'border-radius', 'box-shadow', 'opacity', 'overflow', 'z-index'
	];

	const ID_ATTR = 'data-od-id';
	/** @type {MessagePort | null} */
	let port = null;
	/** @type {'select' | 'interact' | 'comment'} */
	let mode = 'select';
	/** Elements whose rects are reported for comment pins. */
	/** @type {string[]} */
	let tracked = [];
	/** @type {string | null} */
	let hoverId = null;
	/** @type {string[]} */
	let selected = [];
	/** @type {{ id: string, el: HTMLElement, original: string } | null} */
	let editing = null;
	let rafPending = false;
	/** Scroll position to restore after a reload, kept until reached or the user scrolls. */
	/** @type {{ x: number, y: number, until: number } | null} */
	let pendingScroll = null;

	/** @param {FromBridge} msg */
	const send = (msg) => port?.postMessage(msg);

	/** Runtime elements by session id, and back. */
	/** @type {Map<string, WeakRef<Element>>} */
	const runtimeEls = new Map();
	/** @type {WeakMap<Element, string>} */
	const runtimeIds = new WeakMap();
	let runtimeNext = 1;

	/** @param {string} id */
	const byId = (id) => {
		if (id.startsWith('r')) {
			const el = runtimeEls.get(id)?.deref();
			return /** @type {HTMLElement | null} */ (el?.isConnected ? el : null);
		}
		return /** @type {HTMLElement | null} */ (document.querySelector(`[${ID_ATTR}="${CSS.escape(id)}"]`));
	};

	/** In the page's body but not from the source: the page's script made it. */
	/** @param {Element} el */
	const isRuntime = (el) =>
		!el.hasAttribute(ID_ATTR) && !!document.body && el !== document.body && document.body.contains(el);

	/** @param {Element} el */
	const runtimeId = (el) => {
		let id = runtimeIds.get(el);
		if (!id) {
			id = `r${runtimeNext++}`;
			runtimeIds.set(el, id);
			runtimeEls.set(id, new WeakRef(el));
		}
		return id;
	};

	/** @param {Element} el */
	const tagOf = (el) => el.localName.toLowerCase().replace(/[^a-z0-9-]/g, '') || 'element';

	/**
	 * A selector for the live page: ids where there are any, otherwise tag,
	 * up to two classes and :nth-of-type, at most eight steps up.
	 * @param {Element} el
	 */
	const cssPath = (el) => {
		/** @type {string[]} */
		const parts = [];
		/** @type {Element | null} */
		let n = el;
		for (; n && n !== document.body && n !== document.documentElement && parts.length < 8; n = n.parentElement) {
			if (n.id) {
				parts.unshift(`#${CSS.escape(n.id)}`);
				return parts.join(' > ');
			}
			let step = tagOf(n) + [...n.classList].slice(0, 2).map((c) => `.${CSS.escape(c)}`).join('');
			const parentEl = n.parentElement;
			if (parentEl) {
				const same = [...parentEl.children].filter((c) => c.localName === n?.localName);
				if (same.length > 1) step += `:nth-of-type(${same.indexOf(n) + 1})`;
			}
			parts.unshift(step);
		}
		return (n === document.body ? 'body > ' : '') + parts.join(' > ');
	};

	/** @param {Element} el @param {boolean} withHtml @returns {RuntimeInfo} */
	const describe = (el, withHtml) => ({
		tag: tagOf(el),
		classes: [...el.classList].slice(0, 32).map((c) => c.slice(0, 128)),
		selector: cssPath(el).slice(0, 1000),
		html: withHtml ? el.outerHTML.replace(/ data-od-id="[^"]*"/g, '').slice(0, 4000) : '',
		anchorId: el.parentElement?.closest(`[${ID_ATTR}]`)?.getAttribute(ID_ATTR) ?? null
	});

	/** @param {Element} el @returns {Rect} */
	const rectOf = (el) => {
		const r = el.getBoundingClientRect();
		return { x: r.x, y: r.y, w: r.width, h: r.height };
	};

	/**
	 * Nearest element that maps to source.
	 * @param {EventTarget | null} target
	 */
	const identified = (target) => {
		const el = target instanceof Element ? target : null;
		if (el && isRuntime(el)) return { hit: el, id: runtimeId(el), runtime: el };
		const hit = el?.closest(`[${ID_ATTR}]`) ?? null;
		return { hit, id: hit?.getAttribute(ID_ATTR) ?? null, runtime: null };
	};

	const reportRects = () => {
		rafPending = false;
		/** @type {Record<string, Rect>} */
		const rects = {};
		for (const id of new Set([...(hoverId ? [hoverId] : []), ...selected, ...tracked])) {
			const el = byId(id);
			if (el) rects[id] = rectOf(el);
		}
		send({ type: 'rects', rects });
	};
	const scheduleRects = () => {
		if (!rafPending) {
			rafPending = true;
			requestAnimationFrame(reportRects);
		}
	};

	/** True while an event happens inside the element being edited. */
	/** @param {Event} e */
	const insideEdit = (e) => editing !== null && e.target instanceof Node && editing.el.contains(e.target);

	/** Select or comment mode: clicks pick elements instead of reaching the page. */
	const picking = () => mode === 'select' || mode === 'comment';

	/** @param {Event} e */
	const swallow = (e) => {
		if (!picking() || !port || insideEdit(e)) return false;
		// Comment mode keeps the browser's text selection (a comment on part of the text).
		if (mode === 'comment' && (e.type === 'mousedown' || e.type === 'mouseup')) {
			e.stopPropagation();
			return true;
		}
		e.preventDefault();
		e.stopPropagation();
		return true;
	};

	/**
	 * Comment mode: the text selected inside the clicked element, if any.
	 * @param {Element | null} hit
	 */
	const quoteIn = (hit) => {
		if (mode !== 'comment' || !hit) return null;
		const sel = getSelection();
		if (!sel || sel.isCollapsed || !sel.rangeCount) return null;
		const range = sel.getRangeAt(0);
		const common = range.commonAncestorContainer;
		const el = common instanceof Element ? common : common.parentElement;
		if (!el || !(hit === el || hit.contains(el))) return null;
		const text = sel.toString().replace(/\s+/g, ' ').trim();
		return text ? text.slice(0, 500) : null;
	};

	/**
	 * Comment mode with text selected: the element that holds the selection.
	 * @param {EventTarget | null} target
	 */
	const selectionTarget = (target) => {
		if (mode !== 'comment') return target;
		const sel = getSelection();
		if (!sel || sel.isCollapsed || !sel.rangeCount) return target;
		const common = sel.getRangeAt(0).commonAncestorContainer;
		return common instanceof Element ? common : (common.parentElement ?? target);
	};

	/** @param {MouseEvent} e */
	const onMove = (e) => {
		if (!picking() || !port) return;
		const { hit, id, runtime } = identified(e.target);
		if (id === hoverId) return;
		hoverId = id;
		send({ type: 'hover', id, rect: hit ? rectOf(hit) : null, runtime: runtime ? describe(runtime, false) : null });
	};

	/** @param {MouseEvent} e */
	const onClick = (e) => {
		if (!swallow(e)) return;
		const { hit, id, runtime } = identified(selectionTarget(e.target));
		const quote = quoteIn(hit);
		send({ type: 'click', id, rect: hit ? rectOf(hit) : null, shift: e.shiftKey, runtime: runtime ? describe(runtime, true) : null, quote });
		if (quote) getSelection()?.removeAllRanges();
	};

	/** @param {MouseEvent} e */
	const onDblClick = (e) => {
		if (!swallow(e) || mode !== 'select') return;
		const { id } = identified(e.target);
		if (id?.startsWith('e')) send({ type: 'dblclick', id });
	};

	/** @param {string} id */
	const beginEdit = (id) => {
		const el = byId(id);
		if (!el || editing) return;
		editing = { id, el, original: el.textContent ?? '' };
		el.setAttribute('contenteditable', 'plaintext-only');
		if (el.contentEditable !== 'plaintext-only') el.setAttribute('contenteditable', 'true');
		el.spellcheck = false;
		el.focus();
		const range = document.createRange();
		range.selectNodeContents(el);
		const sel = getSelection();
		sel?.removeAllRanges();
		sel?.addRange(range);
		el.addEventListener('keydown', onEditKey);
		el.addEventListener('blur', commitEdit, { once: true });
		el.addEventListener('input', scheduleRects);
	};

	const stopEditing = () => {
		if (!editing) return null;
		const { el } = editing;
		el.removeAttribute('contenteditable');
		el.removeEventListener('keydown', onEditKey);
		el.removeEventListener('blur', commitEdit);
		el.removeEventListener('input', scheduleRects);
		getSelection()?.removeAllRanges();
		const was = editing;
		editing = null;
		return was;
	};

	const commitEdit = () => {
		const was = stopEditing();
		if (!was) return;
		const text = was.el.textContent ?? '';
		if (text === was.original) send({ type: 'editCancelled', id: was.id });
		else send({ type: 'textCommitted', id: was.id, text });
		scheduleRects();
	};

	const cancelEdit = () => {
		const was = stopEditing();
		if (!was) return;
		was.el.textContent = was.original;
		send({ type: 'editCancelled', id: was.id });
		scheduleRects();
	};

	/** @param {KeyboardEvent} e */
	function onEditKey(e) {
		if (e.key === 'Enter' && !e.shiftKey) {
			e.preventDefault();
			commitEdit();
		} else if (e.key === 'Escape') {
			e.preventDefault();
			cancelEdit();
		}
	}

	let styleGen = 0;
	/**
	 * Swap the <link rel=stylesheet> elements that load `files` (paths relative to
	 * the project) for cache-busted copies. The old link is removed once the new
	 * one has loaded, so the page never flashes unstyled. Reports how many links
	 * matched; the parent does a full reload when none did (e.g. a sheet pulled in by a CSS import).
	 * @param {string[]} files
	 */
	const reloadStyles = (files) => {
		const start = performance.now();
		const root = location.pathname.split('/').slice(0, 3).join('/') + '/';
		const wanted = new Set(files.map((f) => root + encodeURI(String(f))));
		const links = /** @type {HTMLLinkElement[]} */ ([...document.querySelectorAll('link[rel~="stylesheet"][href]')]);
		const hits = links.filter((l) => {
			try {
				return wanted.has(new URL(l.href, location.href).pathname);
			} catch {
				return false;
			}
		});
		if (!hits.length) {
			send({ type: 'stylesReloaded', matched: 0, ms: 0 });
			return;
		}
		const gen = ++styleGen;
		let pending = hits.length;
		const done = () => {
			if (--pending === 0) {
				send({ type: 'stylesReloaded', matched: hits.length, ms: performance.now() - start });
				scheduleRects();
			}
		};
		for (const old of hits) {
			const url = new URL(old.href, location.href);
			url.searchParams.set('kiln', String(gen));
			const next = /** @type {HTMLLinkElement} */ (old.cloneNode());
			next.href = url.pathname + url.search;
			const finish = () => {
				old.remove();
				done();
			};
			next.addEventListener('load', finish, { once: true });
			next.addEventListener('error', finish, { once: true });
			old.after(next);
		}
	};

	/** @param {string} id */
	const inspect = (id) => {
		const el = byId(id);
		if (!el) return;
		const cs = getComputedStyle(el);
		/** @type {Record<string, string>} */
		const styles = {};
		for (const p of INSPECT_PROPS) {
			const v = cs.getPropertyValue(p);
			if (v) styles[p] = v.slice(0, 1000);
		}
		const text = el.innerText ?? el.textContent ?? '';
		send({
			type: 'inspected',
			id,
			rect: rectOf(el),
			styles,
			text: text.replace(/\s+/g, ' ').trim().slice(0, 300),
			childCount: el.children.length
		});
	};

	/**
	 * Styles shown while the user edits them in the Studio, before the file is
	 * written: one <style> with `!important` rules, keyed by selector and property.
	 * @type {Map<string, {selector: string, prop: string, value: string}>}
	 */
	const live = new Map();
	/** @type {HTMLStyleElement | null} */
	let liveSheet = null;
	const renderLive = () => {
		if (!live.size) {
			liveSheet?.remove();
			liveSheet = null;
		} else {
			if (!liveSheet) {
				liveSheet = document.createElement('style');
				liveSheet.setAttribute('data-kiln', 'live');
			}
			// Last in the document, so it wins over the page's own sheets.
			if (liveSheet.parentNode !== document.documentElement) document.documentElement.append(liveSheet);
			liveSheet.textContent = [...live.values()].map((l) => `${l.selector} { ${l.prop}: ${l.value} !important; }`).join('\n');
		}
		scheduleRects();
	};
	/** Selectors and values come from the Studio's own editors; refuse anything that could break out of a rule. */
	/** @param {unknown} s @returns {s is string} */
	const safeCss = (s) => typeof s === 'string' && s.length < 400 && !/[{};<>\\]/.test(s);

	/** Keys the Studio handles while the preview has focus. */
	/** @param {KeyboardEvent} e */
	const onKeyDown = (e) => {
		if (!port || !picking() || editing || e.ctrlKey) return;
		const meta = e.metaKey;
		const alt = e.altKey;
		const k = e.key;
		const nav = !meta && !alt && (k === 'Enter' || k === 'Tab' || k === 'Escape' || k === 'Backspace' || k === 'Delete');
		const cmd = meta && !alt && (k === 'z' || k === 'Z' || k === 'd' || k === 'D');
		const move = alt && !meta && (k === 'ArrowUp' || k === 'ArrowDown');
		if (!nav && !cmd && !move) return;
		e.preventDefault();
		e.stopPropagation();
		send({ type: 'key', key: k, shift: e.shiftKey, meta, alt });
	};

	/** @param {MessageEvent} e */
	const onParent = (e) => {
		/** @type {ToBridge} */
		const msg = e.data;
		switch (msg?.type) {
			case 'setMode':
				mode = msg.mode === 'interact' || msg.mode === 'comment' ? msg.mode : 'select';
				if (mode !== 'comment') getSelection()?.removeAllRanges();
				if (mode === 'interact' && hoverId) {
					hoverId = null;
					send({ type: 'hover', id: null, rect: null, runtime: null });
				}
				break;
			case 'track':
				tracked = Array.isArray(msg.ids) ? msg.ids.slice(0, 200).map(String) : [];
				scheduleRects();
				break;
			case 'highlight':
				hoverId = typeof msg.id === 'string' ? msg.id : null;
				scheduleRects();
				break;
			case 'reveal': {
				const el = byId(String(msg.id));
				if (!el) break;
				const r = el.getBoundingClientRect();
				if (r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left > innerWidth) el.scrollIntoView({ block: 'center', inline: 'nearest' });
				scheduleRects();
				break;
			}
			case 'inspect':
				inspect(String(msg.id));
				break;
			case 'select':
				selected = Array.isArray(msg.ids) ? msg.ids.slice(0, 200).map(String) : [];
				hoverId = null;
				scheduleRects();
				break;
			case 'beginEdit':
				beginEdit(String(msg.id));
				break;
			case 'endEdit': {
				const el = byId(String(msg.id));
				if (el && typeof msg.revertTo === 'string') el.textContent = msg.revertTo;
				scheduleRects();
				break;
			}
			case 'reloadStyles':
				if (Array.isArray(msg.files)) reloadStyles(msg.files.slice(0, 50).map(String));
				break;
			case 'liveStyle': {
				if (!safeCss(msg.selector) || !/^-?-?[a-z][a-z0-9-]*$/.test(String(msg.prop))) break;
				const key = `${msg.selector}|${msg.prop}`;
				if (msg.value === null || msg.value === undefined) live.delete(key);
				else if (safeCss(msg.value)) live.set(key, { selector: msg.selector, prop: msg.prop, value: msg.value });
				renderLive();
				if (selected.length === 1) inspect(selected[0]);
				break;
			}
			case 'clearLive':
				live.clear();
				renderLive();
				break;
			case 'restoreScroll':
				pendingScroll = { x: Number(msg.x) || 0, y: Number(msg.y) || 0, until: performance.now() + 2000 };
				if (document.readyState === 'complete') applyScroll();
				break;
		}
	};

	/**
	 * Pages often grow after `load` (scripts render content, images arrive), which
	 * clamps an early scrollTo. Keep re-applying while the page grows, for up to 2s
	 * or until the user scrolls on their own.
	 */
	const applyScroll = () => {
		const target = pendingScroll;
		if (!target) return;
		scrollTo(target.x, target.y);
		const reached = Math.abs(scrollY - target.y) < 2 && Math.abs(scrollX - target.x) < 2;
		if (reached || performance.now() > target.until) {
			pendingScroll = null;
			growth.disconnect();
		} else {
			growth.observe(document.documentElement);
		}
	};
	const growth = new ResizeObserver(() => applyScroll());
	const userScrolled = () => {
		pendingScroll = null;
		growth.disconnect();
	};
	for (const type of ['wheel', 'touchstart', 'keydown']) addEventListener(type, userScrolled, { passive: true, capture: true });

	addEventListener('message', (e) => {
		// Only the embedding window may connect, and only once.
		if (port || e.source !== parent || !e.data || e.data.kiln !== 'connect' || !e.ports[0]) return;
		port = e.ports[0];
		port.onmessage = onParent;
		send({ type: 'ready', path: location.pathname, title: document.title, scroll: { x: scrollX, y: scrollY } });
	});

	addEventListener('load', applyScroll);
	document.addEventListener('mousemove', onMove, true);
	document.addEventListener('mouseleave', () => {
		if (hoverId === null || !port) return;
		hoverId = null;
		send({ type: 'hover', id: null, rect: null, runtime: null });
	});
	document.addEventListener('keydown', onKeyDown, true);
	document.addEventListener('click', onClick, true);
	document.addEventListener('dblclick', onDblClick, true);
	for (const type of ['mousedown', 'mouseup', 'auxclick', 'submit', 'contextmenu']) {
		document.addEventListener(type, swallow, true);
	}
	addEventListener(
		'scroll',
		() => {
			if (!port) return;
			send({ type: 'scroll', x: scrollX, y: scrollY });
			scheduleRects();
		},
		{ passive: true, capture: true }
	);
	addEventListener('resize', scheduleRects);
	addEventListener('error', (e) => send({ type: 'pageError', message: String(e.message).slice(0, 4000) }));
})();
