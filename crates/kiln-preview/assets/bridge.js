// @ts-check
/**
 * Kiln preview bridge. Injected as the first script of every previewed page.
 *
 * It waits for one handshake from the parent window carrying a MessagePort, then
 * reports hover, clicks, rects and scroll over that port, and runs inline text
 * edits. It adds nothing to the DOM: overlays are drawn by the parent.
 * Message shapes: src/lib/bridge/protocol.ts.
 */
(() => {
	/** @typedef {import('../../../src/lib/bridge/protocol').ToBridge} ToBridge */
	/** @typedef {import('../../../src/lib/bridge/protocol').FromBridge} FromBridge */
	/** @typedef {import('../../../src/lib/bridge/protocol').Rect} Rect */

	const ID_ATTR = 'data-od-id';
	/** @type {MessagePort | null} */
	let port = null;
	/** @type {'select' | 'interact'} */
	let mode = 'select';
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

	/** @param {string} id */
	const byId = (id) => /** @type {HTMLElement | null} */ (document.querySelector(`[${ID_ATTR}="${CSS.escape(id)}"]`));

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
		const hit = el?.closest(`[${ID_ATTR}]`) ?? null;
		return { hit, id: hit?.getAttribute(ID_ATTR) ?? null, runtimeTag: el && el !== hit ? el.localName : null };
	};

	const reportRects = () => {
		rafPending = false;
		/** @type {Record<string, Rect>} */
		const rects = {};
		for (const id of new Set([...(hoverId ? [hoverId] : []), ...selected])) {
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

	/** @param {Event} e */
	const swallow = (e) => {
		if (mode !== 'select' || !port || insideEdit(e)) return false;
		e.preventDefault();
		e.stopPropagation();
		return true;
	};

	/** @param {MouseEvent} e */
	const onMove = (e) => {
		if (mode !== 'select' || !port) return;
		const { hit, id, runtimeTag } = identified(e.target);
		if (id === hoverId) return;
		hoverId = id;
		send({ type: 'hover', id, rect: hit ? rectOf(hit) : null, runtimeTag });
	};

	/** @param {MouseEvent} e */
	const onClick = (e) => {
		if (!swallow(e)) return;
		const { hit, id } = identified(e.target);
		send({ type: 'click', id, rect: hit ? rectOf(hit) : null, shift: e.shiftKey });
	};

	/** @param {MouseEvent} e */
	const onDblClick = (e) => {
		if (!swallow(e)) return;
		const { id } = identified(e.target);
		if (id) send({ type: 'dblclick', id });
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

	/** @param {MessageEvent} e */
	const onParent = (e) => {
		/** @type {ToBridge} */
		const msg = e.data;
		switch (msg?.type) {
			case 'setMode':
				mode = msg.mode === 'interact' ? 'interact' : 'select';
				if (mode === 'interact' && hoverId) {
					hoverId = null;
					send({ type: 'hover', id: null, rect: null, runtimeTag: null });
				}
				break;
			case 'select':
				selected = Array.isArray(msg.ids) ? msg.ids.slice(0, 200).map(String) : [];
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
		send({ type: 'hover', id: null, rect: null, runtimeTag: null });
	});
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
