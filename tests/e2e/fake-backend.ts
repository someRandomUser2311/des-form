import type { Page } from '@playwright/test';

/**
 * A fake Tauri backend for UI tests in a plain browser: answers the provider,
 * model, chat and usage commands from in-page state and streams Channel messages
 * like the real IPC does. The real commands are covered by Rust tests and the
 * native self-test (`/dev/selftest`).
 */
export async function installFakeBackend(page: Page, opts: { onboarded?: boolean } = {}) {
	await page.addInitScript((onboarded: boolean) => {
		type Row = Record<string, unknown>;
		const callbacks = new Map<number, (m: unknown) => void>();
		let nextCb = 1;
		const now = () => Date.now();
		const state = {
			providers: [] as Row[],
			models: [] as Row[],
			usage: [] as Row[],
			keys: new Map<string, string>(),
			settings: { defaultModelId: null as string | null, onboarded, keychain: true },
			cancelled: new Set<string>(),
			calls: [] as { cmd: string; args: Row }[]
		};
		// Survive full page loads within a test (sessionStorage is per tab).
		const saved = sessionStorage.getItem('kiln-fake');
		if (saved) {
			const o = JSON.parse(saved);
			Object.assign(state, o, { keys: new Map(o.keys), cancelled: new Set(o.cancelled) });
		}
		const persist = () =>
			sessionStorage.setItem('kiln-fake', JSON.stringify({ ...state, keys: [...state.keys], cancelled: [...state.cancelled] }));
		(window as unknown as { __fake: typeof state }).__fake = state;
		let seq = state.providers.length + state.models.length + 100;
		const id = () => `id${seq++}`;
		const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

		function send(ch: { id: number }, message: unknown, index: number) {
			callbacks.get(ch.id)?.({ index, message });
		}

		function addModel(providerId: string, name: string, source: string) {
			let m = state.models.find((x) => x.providerId === providerId && x.name === name);
			if (!m) {
				m = {
					id: id(), providerId, name, source, toolsDetected: null, visionDetected: null, streamUsage: null,
					toolsOverride: null, visionOverride: null, contextWindow: name.startsWith('fake-gpt') ? 128000 : null,
					maxOutput: null, tokenParam: 'max_tokens', priceIn: null, priceOut: null, priceCached: null,
					lastTestedAt: null, createdAt: now()
				};
				state.models.push(m);
			}
			return m;
		}

		function logUsage(p: Row, model: string, purpose: string, status: string, extra: Row = {}) {
			const u = {
				id: state.usage.length + 1, at: now(), projectId: null, chatId: purpose === 'chat' ? 'scratch' : null, messageId: null,
				runId: null, role: null, purpose, providerId: p.id, providerName: p.name, model, promptTokens: 24, completionTokens: 12,
				cachedTokens: 0, reasoningTokens: null, estimated: status === 'cancelled', ttftMs: 120, latencyMs: 640, status,
				httpStatus: 200, errorCode: status === 'cancelled' ? 'cancelled' : null, retries: 0, costUsd: null, ...extra
			};
			state.usage.unshift(u);
			return u;
		}

		const handlers: Record<string, (a: Row) => unknown> = {
			app_info: () => ({ version: '0.0.1', tauriVersion: '2', os: 'macos', arch: 'aarch64' }),
			dev_startup: () => null,
			dev_log: () => null,
			preview_asset_mode: () => 'fullyLocal',
			set_preview_asset_mode: () => null,
			app_settings: () => ({ ...state.settings }),
			set_onboarded: (a) => ((state.settings.onboarded = a.done as boolean), null),
			set_default_model: (a) => ((state.settings.defaultModelId = a.modelId as string), null),
			list_providers: () => structuredClone(state.providers),
			list_models: (a) => structuredClone(state.models.filter((m) => !a.providerId || m.providerId === a.providerId)),
			usage_recent: () => structuredClone(state.usage),
			save_provider: (a) => {
				const input = a.input as Row;
				let p = state.providers.find((x) => x.id === input.id);
				if (!p) {
					p = { id: id(), createdAt: now(), lastTest: null };
					state.providers.push(p);
				}
				const key = input.apiKey as string | null;
				if (key) state.keys.set(p.id as string, key);
				if (key === '') state.keys.delete(p.id as string);
				const k = state.keys.get(p.id as string);
				Object.assign(p, {
					kind: input.kind, name: input.name, baseUrl: input.baseUrl, azureApiVersion: input.azureApiVersion ?? null,
					azureV1Route: input.azureV1Route, allowPrivateNetwork: input.allowPrivateNetwork, updatedAt: now(),
					headers: (input.headers as Row[]).map((h) => ({ name: h.name, secret: h.secret, value: h.secret ? null : h.value })),
					keyHint: k ? (k.length >= 8 ? k.slice(-4) : 'set') : null
				});
				return structuredClone(p);
			},
			delete_provider: (a) => {
				state.providers = state.providers.filter((p) => p.id !== a.id);
				state.models = state.models.filter((m) => m.providerId !== a.id);
				return null;
			},
			add_model: (a) => {
				const p = state.providers.find((x) => x.id === a.providerId)!;
				return structuredClone(addModel(a.providerId as string, a.name as string, p.kind === 'azure' ? 'deployment' : 'manual'));
			},
			update_model: (a) => {
				const m = state.models.find((x) => x.id === a.id)!;
				Object.assign(m, a.patch as Row);
				return structuredClone(m);
			},
			delete_model: (a) => ((state.models = state.models.filter((m) => m.id !== a.id)), null),
			refresh_models: (a) => structuredClone(state.models.filter((m) => m.providerId === a.providerId)),
			chat_cancel: (a) => (state.cancelled.add(a.requestId as string), true)
		};

		const asyncHandlers: Record<string, (a: Row) => Promise<unknown>> = {
			async test_provider(a) {
				const p = state.providers.find((x) => x.id === a.id)!;
				const ch = a.onCheck as { id: number };
				const bad = state.keys.get(p.id as string)?.includes('bad');
				const checks: Row[] = [];
				const push = async (c: Row) => {
					await sleep(120);
					checks.push(c);
					send(ch, c, checks.length - 1);
				};
				if (bad) {
					await push({ kind: 'auth', ok: false, ms: 80, detail: 'the provider rejected the key: Incorrect API key provided.' });
				} else {
					await push({ kind: 'auth', ok: true, ms: 40, detail: 'Connected · 3 models listed' });
					if (p.kind !== 'azure') for (const n of ['fake-gpt', 'fake-mini', 'text-embedding-3-small']) addModel(p.id as string, n, 'discovered');
					await push({ kind: 'stream', ok: true, ms: 310, detail: 'Streaming works · first token 120 ms · usage reported' });
					await push({ kind: 'tools', ok: true, ms: 280, detail: 'Tool calling works' });
					await push({ kind: 'vision', ok: true, ms: 400, detail: 'Vision works' });
				}
				const ok = !bad;
				p.lastTest = { at: now(), ok, ms: 900, error: ok ? null : checks[0].detail };
				let model: Row | null = null;
				if (ok) {
					const name = (a.model as string | null) ?? 'fake-gpt';
					model = addModel(p.id as string, name, 'manual');
					Object.assign(model, { toolsDetected: true, visionDetected: true, streamUsage: true, lastTestedAt: now() });
					logUsage(p, name, 'test', 'ok');
				}
				return structuredClone({ ok, model, checks, provider: p, models: state.models.filter((m) => m.providerId === p.id) });
			},
			async chat_send(a) {
				const m = state.models.find((x) => x.id === a.modelId)!;
				const p = state.providers.find((x) => x.id === m.providerId)!;
				const ch = a.onEvent as { id: number };
				const words = 'This is a streamed reply from the fake backend, long enough to stop halfway through if you want to.'.split(' ');
				let text = '';
				let i = 0;
				for (const w of words) {
					if (state.cancelled.has(a.requestId as string)) {
						const usage = logUsage(p, m.name as string, 'chat', 'cancelled');
						return { completion: { text, reasoning: '', toolCalls: [], finishReason: null, usage: null }, error: { kind: 'cancelled' }, usage };
					}
					await sleep(90);
					const t = (i ? ' ' : '') + w;
					text += t;
					send(ch, { type: 'textDelta', text: t }, i++);
				}
				const usage = logUsage(p, m.name as string, 'chat', 'ok');
				return { completion: { text, reasoning: '', toolCalls: [], finishReason: 'stop', usage: null }, error: null, usage };
			}
		};

		(window as unknown as { isTauri: boolean }).isTauri = true;
		(window as unknown as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {
			metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
			transformCallback(cb: (m: unknown) => void) {
				const n = nextCb++;
				callbacks.set(n, cb);
				return n;
			},
			unregisterCallback(n: number) {
				callbacks.delete(n);
			},
			convertFileSrc: (p: string) => p,
			async invoke(cmd: string, args: Row = {}) {
				state.calls.push({ cmd, args: JSON.parse(JSON.stringify(args)) });
				try {
					if (asyncHandlers[cmd]) return await asyncHandlers[cmd](args);
					if (handlers[cmd]) return handlers[cmd](args);
				} finally {
					persist();
				}
				throw { kind: 'internal', message: `fake backend: no command ${cmd}` };
			}
		};
	}, opts.onboarded ?? false);
}
