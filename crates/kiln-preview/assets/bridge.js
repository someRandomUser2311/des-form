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
		if (motionFocus) {
			const t = motionTracks.find((x) => x.id === motionFocus);
			send({ type: 'motionRects', id: motionFocus, rects: t ? motionTargets(t).slice(0, 100).map((x) => rectOf(x.el)) : [] });
		}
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
		if (motionTracks.length && e.target instanceof Element) send({ type: 'motionPicked', tracks: motionPick(e.target) });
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

	// ------------------------------------------------------------ forced states
	// AN-9: hold :hover, :active or :focus on an element (and a state class)
	// without the pointer. The page's rules for that pseudo-class are copied with
	// the pseudo-class replaced by an attribute the bridge sets. Linked
	// stylesheets are read with fetch (the sandboxed page can't read their rules).

	const FORCE_ATTR = 'data-kiln-force';
	/** @type {{ selector: string, state: string | null, cls: string | null, els: Element[] } | null} */
	let forced = null;
	/** @type {HTMLStyleElement | null} */
	let forceSheet = null;
	/** @type {Map<string, Promise<CSSRuleList | null>>} */
	const sheetRules = new Map();
	let forceRun = 0;

	/** @param {CSSStyleSheet} sheet @returns {Promise<CSSRuleList | null>} */
	const rulesOf = (sheet) => {
		try {
			return Promise.resolve(sheet.cssRules);
		} catch {
			const href = sheet.href;
			if (!href) return Promise.resolve(null);
			let p = sheetRules.get(href);
			if (!p) {
				p = fetch(href)
					.then((r) => (r.ok ? r.text() : ''))
					.then((text) => {
						const copy = new CSSStyleSheet();
						copy.replaceSync(text);
						return copy.cssRules;
					})
					.catch(() => null);
				sheetRules.set(href, p);
			}
			return p;
		}
	};

	/** The rules for `state`, with the pseudo-class swapped for the attribute. */
	/** @param {CSSRuleList} rules @param {string} state @returns {string[]} */
	const forcedRules = (rules, state) => {
		const pseudo = state === 'focus' ? /:focus(-visible)?(?![-\w])/g : new RegExp(`:${state}(?![-\\w])`, 'g');
		/** @type {string[]} */
		const out = [];
		for (const rule of rules) {
			if (rule instanceof CSSStyleRule) {
				if (!pseudo.test(rule.selectorText)) continue;
				pseudo.lastIndex = 0;
				out.push(`${rule.selectorText.replace(pseudo, `[${FORCE_ATTR}~="${state}"]`)} { ${rule.style.cssText} }`);
			} else if (rule instanceof CSSMediaRule || rule instanceof CSSSupportsRule) {
				const inner = forcedRules(rule.cssRules, state);
				if (inner.length) out.push(`@${rule instanceof CSSMediaRule ? 'media' : 'supports'} ${rule.conditionText} { ${inner.join('\n')} }`);
			}
		}
		return out;
	};

	const clearForce = () => {
		if (forced) {
			for (const el of forced.els) {
				el.removeAttribute(FORCE_ATTR);
				if (forced.cls) el.classList.remove(forced.cls);
			}
		}
		forced = null;
		forceSheet?.remove();
		forceSheet = null;
	};

	/** @param {string | null} selector @param {string | null} state @param {string | null} cls */
	const forceState = async (selector, state, cls) => {
		const run = ++forceRun;
		clearForce();
		if (!selector || !safeCss(selector) || (!state && !cls)) return scheduleRects();
		const targets = queryAll(selector).slice(0, 200);
		/** @type {Element[]} */
		const els = [];
		for (const t of targets) {
			if (cls) t.classList.add(cls);
			// :hover and :active also match the element's ancestors.
			for (let el = /** @type {Element | null} */ (t); el && el !== document.documentElement; el = state === 'focus' ? null : el.parentElement) {
				if (state) {
					const cur = (el.getAttribute(FORCE_ATTR) ?? '').split(' ').filter(Boolean);
					if (!cur.includes(state)) el.setAttribute(FORCE_ATTR, [...cur, state].join(' '));
				}
				if (!els.includes(el)) els.push(el);
			}
		}
		forced = { selector, state, cls, els };
		if (state) {
			const lists = await Promise.all([...document.styleSheets].filter((sh) => !(sh.ownerNode instanceof Element && sh.ownerNode.hasAttribute('data-kiln'))).map(rulesOf));
			if (run !== forceRun) return;
			forceSheet = document.createElement('style');
			forceSheet.setAttribute('data-kiln', 'force');
			forceSheet.textContent = lists.flatMap((l) => (l ? forcedRules(l, state) : [])).join('\n');
			document.documentElement.append(forceSheet);
		}
		scheduleRects();
	};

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

	// ---------------------------------------------------------------- motion
	// Animate mode serves the page without motion.css/motion.js (timeline mode);
	// the parent sends the playback plan and the bridge builds paused WAAPI
	// animations from it, then seeks them to the playhead.

	/** @type {Animation[]} */
	let motionAnims = [];
	/** Tracks of the loaded scene (for picking and outlines). */
	/** @type {any[]} */
	let motionTracks = [];
	/** Track whose elements are outlined (their rects are reported with the others). */
	/** @type {string | null} */
	let motionFocus = null;
	const MOTION_PROP = /^[a-zA-Z]{1,32}$/;

	/** Stagger position of child i of n; the same as kmOrder in motion.js. */
	/** @param {number} i @param {number} n @param {string} order */
	const kmOrder = (i, n, order) => {
		if (order === 'last') return n - 1 - i;
		if (order === 'center') return Math.abs(i - (n - 1) / 2);
		if (order === 'random') {
			const p = [...Array(n).keys()];
			let s = (Math.imul(n, 2654435761) ^ 0x9e3779b9) >>> 0;
			for (let k = n - 1; k > 0; k--) {
				s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
				const j = s % (k + 1);
				[p[k], p[j]] = [p[j], p[k]];
			}
			return p.indexOf(i);
		}
		return i;
	};

	/** @param {unknown} frames @returns {Keyframe[] | null} */
	const motionFrames = (frames) => {
		if (!Array.isArray(frames) || frames.length > 64) return null;
		/** @type {Keyframe[]} */
		const out = [];
		for (const f of frames) {
			const offset = Number(f?.offset);
			if (!Number.isFinite(offset) || offset < 0 || offset > 1 || !f.props || typeof f.props !== 'object') return null;
			/** @type {Keyframe} */
			const k = { offset };
			for (const [prop, value] of Object.entries(f.props)) {
				if (MOTION_PROP.test(prop) && safeCss(value)) k[prop] = value;
			}
			out.push(k);
		}
		return out;
	};

	/** @param {string} sel */
	const queryAll = (sel) => {
		try {
			return safeCss(sel) ? [...document.querySelectorAll(sel)] : [];
		} catch {
			return [];
		}
	};

	/** The animated elements of a track and their stagger index. */
	/** @param {any} t @returns {{ el: Element, i: number, n: number }[]} */
	const motionTargets = (t) => {
		const containers = queryAll(String(t.selector));
		if (!t.children) return containers.map((el) => ({ el, i: 0, n: 1 }));
		/** @type {{ el: Element, i: number, n: number }[]} */
		const out = [];
		for (const c of containers) {
			/** @type {Element[]} */
			let kids;
			try {
				kids = [...c.children].filter((k) => safeCss(t.children) && k.matches(String(t.children)));
			} catch {
				kids = [];
			}
			kids.forEach((el, i) => out.push({ el, i, n: kids.length }));
		}
		return out;
	};

	const motionClear = () => {
		for (const a of motionAnims) a.cancel();
		motionAnims = [];
		motionTracks = [];
	};

	/**
	 * Tracks that animate the clicked element or an ancestor at most two levels
	 * up (or its staggered group), nearest first.
	 * @param {Element} target
	 */
	const motionPick = (target) => {
		/** @type {{ id: string, depth: number }[]} */
		const hits = [];
		for (const t of motionTracks) {
			let best = Infinity;
			const els = [...motionTargets(t).map((x) => x.el), ...queryAll(String(t.selector))];
			for (const el of els) {
				let d = 0;
				for (let a = /** @type {Element | null} */ (target); a && d <= 2; a = a.parentElement, d++) {
					if (a === el) {
						best = Math.min(best, d);
						break;
					}
				}
			}
			if (best <= 2) hits.push({ id: String(t.id).slice(0, 64), depth: best });
		}
		return hits.sort((a, b) => a.depth - b.depth).slice(0, 20).map((h) => h.id);
	};

	/** Scroll the first element of the scene into view, if it's off screen. */
	const motionReveal = () => {
		for (const t of motionTracks) {
			const el = motionTargets(t)[0]?.el ?? queryAll(String(t.selector))[0];
			if (!el) continue;
			const r = el.getBoundingClientRect();
			if (r.bottom < 0 || r.top > innerHeight) el.scrollIntoView({ block: 'center' });
			return;
		}
	};

	/** @param {any[]} tracks @param {boolean} reduced @param {number} at @param {boolean} reveal */
	const motionLoad = (tracks, reduced, at, reveal) => {
		motionClear();
		motionTracks = tracks.slice(0, 200).filter((t) => typeof t?.id === 'string');
		/** @type {Record<string, number>} */
		const counts = {};
		for (const t of tracks.slice(0, 200)) {
			if (typeof t?.id !== 'string') continue;
			const targets = motionTargets(t);
			counts[t.id.slice(0, 64)] = targets.length;
			const frames = motionFrames(reduced ? t.reduced : t.keyframes);
			if (!frames || frames.length === 0) continue;
			const easing =
				typeof t.easing === 'string' && CSS.supports('animation-timing-function', t.easing)
					? t.easing
					: typeof t.easingFallback === 'string' && CSS.supports('animation-timing-function', t.easingFallback)
						? t.easingFallback
						: 'ease';
			const iterations = t.iterations === null ? Infinity : Math.max(0, Number(t.iterations) || 1);
			const direction = ['normal', 'reverse', 'alternate', 'alternate-reverse'].includes(t.direction) ? t.direction : 'normal';
			const fill = ['none', 'forwards', 'backwards', 'both'].includes(t.fill) ? t.fill : 'both';
			for (const { el, i, n } of targets) {
				try {
					const a = el.animate(frames, {
						duration: Math.max(1, Number(t.durationMs) || 1),
						delay: (Number(t.delayMs) || 0) + kmOrder(i, n, String(t.order)) * (Number(t.stepMs) || 0),
						iterations,
						direction,
						fill,
						easing
					});
					a.pause();
					a.currentTime = at;
					motionAnims.push(a);
				} catch {
					// A value WAAPI rejects: skip this element rather than the whole plan.
				}
			}
		}
		send({ type: 'motionLoaded', counts });
		if (reveal) motionReveal();
		scheduleRects();
	};

	/** @param {number} ms */
	const motionSeek = (ms) => {
		for (const a of motionAnims) a.currentTime = ms;
		if (motionFocus) scheduleRects();
	};

	// ---- slides (decks: <section class="slide">) -------------------------------

	const slideEls = () => [...document.querySelectorAll('.slide')].slice(0, 300);
	let slideSig = '';
	let slideCur = -1;
	/** @type {{ index: number, y: number } | null} */
	let slideHold = null;
	/** @type {ReturnType<typeof setTimeout> | undefined} */
	let slideTimer;
	/** @param {Element} el @param {number} i */
	const slideTitle = (el, i) =>
		(el.querySelector('h1, h2, h3')?.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 120) || `Slide ${i + 1}`;
	/** The slide under the top third of the viewport (or the nearest one). @param {Element[]} els */
	const currentSlide = (els) => {
		let best = -1;
		let bestD = Infinity;
		const line = innerHeight / 3;
		els.forEach((el, i) => {
			const r = el.getBoundingClientRect();
			const d = r.top <= line && r.bottom >= line ? 0 : Math.min(Math.abs(r.top - line), Math.abs(r.bottom - line));
			if (d < bestD) {
				bestD = d;
				best = i;
			}
		});
		return best;
	};
	/** Tell the parent the slide list and the current slide when either changes. @param {boolean} [force] */
	const reportSlides = (force = false) => {
		if (!port) return;
		const els = slideEls();
		const slides = els.map((el, i) => ({ id: el.getAttribute(ID_ATTR), title: slideTitle(el, i) }));
		const sig = JSON.stringify(slides);
		// After goSlide the asked-for slide stays current until the page scrolls on:
		// the last slides of a short deck can't reach the top of the viewport.
		if (slideHold && (Math.abs(scrollY - slideHold.y) > 2 || slideHold.index >= els.length)) slideHold = null;
		const current = slideHold ? slideHold.index : currentSlide(els);
		if (!force && sig === slideSig && current === slideCur) return;
		slideSig = sig;
		slideCur = current;
		send({ type: 'slides', slides, current });
	};
	const scheduleSlides = () => {
		clearTimeout(slideTimer);
		slideTimer = setTimeout(() => reportSlides(), 120);
	};
	new MutationObserver(scheduleSlides).observe(document.documentElement, { childList: true, subtree: true, characterData: true });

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
			case 'motionLoad':
				if (Array.isArray(msg.tracks)) motionLoad(msg.tracks, msg.reduced === true, Math.max(0, Number(msg.at) || 0), msg.reveal === true);
				break;
			case 'motionFocus':
				motionFocus = typeof msg.id === 'string' ? msg.id.slice(0, 64) : null;
				scheduleRects();
				break;
			case 'motionSeek':
				motionSeek(Math.max(0, Number(msg.ms) || 0));
				break;
			case 'motionClear':
				motionClear();
				break;
			case 'forceState': {
				const state = msg.state === 'hover' || msg.state === 'active' || msg.state === 'focus' ? msg.state : null;
				const cls = typeof msg.cls === 'string' && /^-?[_a-zA-Z][\w-]{0,80}$/.test(msg.cls) ? msg.cls : null;
				void forceState(typeof msg.selector === 'string' ? msg.selector : null, state, cls);
				break;
			}
			case 'goSlide': {
				const els = slideEls();
				const index = Math.max(0, Math.min(els.length - 1, Math.floor(Number(msg.index) || 0)));
				const el = els[index];
				if (!el) break;
				pendingScroll = null;
				el.scrollIntoView({ block: 'start', inline: 'nearest', behavior: 'instant' });
				slideHold = { index, y: scrollY };
				reportSlides(true);
				break;
			}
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
		reportSlides(true);
	});

	addEventListener('load', () => {
		applyScroll();
		reportSlides();
	});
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
			scheduleSlides();
		},
		{ passive: true, capture: true }
	);
	addEventListener('resize', scheduleRects);
	addEventListener('error', (e) => send({ type: 'pageError', message: String(e.message).slice(0, 4000) }));
})();
