<script lang="ts">
	/**
	 * Debug-only provider self-test: `KILN_DEV_SELFTEST=http://127.0.0.1:4320 npm run tauri dev`
	 * runs the real commands (keychain/secret store, database, HTTP client, channels)
	 * against mockllm inside the app's webview, logging each step to the app log
	 * (`kiln::ui` target). It creates providers and removes them again.
	 */
	import { onMount } from 'svelte';
	import { commands } from '#lib/ipc/bindings.ts';
	import {
		addModel,
		cancelCall,
		chatSend,
		deleteProvider,
		listModels,
		saveProvider,
		testProvider,
		usageRecent,
		type Check,
		type StreamEvent
	} from '#lib/ipc/llm.ts';

	let lines = $state<{ ok: boolean; text: string }[]>([]);
	let done = $state<boolean | null>(null);

	function log(ok: boolean, text: string) {
		lines.push({ ok, text });
		void commands.devLog(`SELFTEST ${ok ? 'ok  ' : 'FAIL'} ${text}`);
	}

	function expect(cond: boolean, text: string) {
		log(cond, text);
		if (!cond) throw new Error(text);
	}

	async function run(base: string) {
		const created: string[] = [];
		try {
			// OpenAI-compatible provider + 4 checks over a Channel.
			const p = await saveProvider({
				kind: 'openai',
				name: 'Selftest mock',
				baseUrl: `${base}/v1`,
				azureV1Route: false,
				headers: [{ name: 'x-selftest', secret: true, value: 'header-secret-value' }],
				allowPrivateNetwork: true,
				apiKey: 'sk-mock'
			});
			created.push(p.id);
			expect(p.keyHint !== null && p.headers[0].value == null, `saved provider · keyHint=${p.keyHint} · secret header value not returned`);
			const seen: Check[] = [];
			const t = await testProvider(p.id, 'mock-gpt', (c) => seen.push(c));
			expect(t.ok && seen.length === 4, `connection test: ${t.checks.map((c) => `${c.kind}=${c.ok}`).join(' ')} · ${seen.length} channel messages`);
			expect(!!t.model && t.model.toolsDetected === true && t.model.visionDetected === true && t.model.streamUsage === true, 'capabilities recorded on mock-gpt');
			const models = await listModels(p.id);
			expect(models.length >= 8, `${models.length} models discovered`);

			// Missing capabilities.
			const nt = await testProvider(p.id, 'mock-novision', () => {});
			expect(!nt.ok && nt.checks.find((c) => c.kind === 'vision')?.ok === false, 'mock-novision: vision check fails');

			// Streaming chat with usage + TTFT.
			const gpt = models.find((m) => m.name === 'mock-gpt')!;
			let deltas = 0;
			const r = await chatSend('selftest:1', gpt.id, [{ role: 'user', content: 'hello from the app' }], (e: StreamEvent) => {
				if (e.type === 'textDelta') deltas++;
			});
			expect(!r.error && r.completion.text.startsWith('Hello from mock-gpt'), `chat reply streamed in ${deltas} deltas: “${r.completion.text}”`);
			expect(r.usage.promptTokens != null && !r.usage.estimated && r.usage.ttftMs != null, `usage row ${r.usage.id}: ${r.usage.promptTokens} in · ${r.usage.completionTokens} out · ttft ${r.usage.ttftMs} ms · ${r.usage.latencyMs} ms`);

			// Cancel mid-stream.
			const slow = models.find((m) => m.name === 'mock-slow')!;
			let got = 0;
			setTimeout(() => void cancelCall('selftest:2'), 600);
			const c = await chatSend('selftest:2', slow.id, [{ role: 'user', content: 'go' }], (e) => {
				if (e.type === 'textDelta') got++;
			});
			expect(c.error?.kind === 'cancelled' && c.usage.status === 'cancelled' && got > 0 && got < 60, `cancelled after ${got} words · latency ${c.usage.latencyMs} ms · estimated=${c.usage.estimated}`);

			// Retry on 429.
			const r429 = models.find((m) => m.name === 'mock-429')!;
			const rr = await chatSend('selftest:3', r429.id, [{ role: 'user', content: 'hi' }], () => {});
			expect(!rr.error && rr.usage.retries === 1, `429 retried ${rr.usage.retries}× then ok`);

			// No stream usage: learned and estimated.
			const nu = models.find((m) => m.name === 'mock-nousage')!;
			const ru = await chatSend('selftest:4', nu.id, [{ role: 'user', content: 'hi' }], () => {});
			const nuAfter = (await listModels(p.id)).find((m) => m.id === nu.id)!;
			expect(!ru.error && ru.usage.estimated && nuAfter.streamUsage === false, 'mock-nousage: tokens estimated, streamUsage=false saved');

			// Azure deployments route.
			const a = await saveProvider({
				kind: 'azure',
				name: 'Selftest Azure',
				baseUrl: base,
				azureApiVersion: '2024-10-21',
				azureV1Route: false,
				headers: [],
				allowPrivateNetwork: true,
				apiKey: 'azure-mock'
			});
			created.push(a.id);
			await addModel(a.id, 'mock-gpt');
			const at = await testProvider(a.id, 'mock-gpt', () => {});
			expect(at.ok, `azure deployment test: ${at.checks.map((c) => `${c.kind}=${c.ok}`).join(' ')}`);
			expect((await listModels(a.id)).length === 1, 'azure: /models not added as deployments');

			// Bad key.
			const bad = await saveProvider({ ...p, id: p.id, kind: 'openai', baseUrl: `${base}/v1`, headers: [], apiKey: 'sk-wrong-key-123' });
			const bt = await testProvider(bad.id, 'mock-gpt', () => {});
			expect(!bt.ok && bt.checks.length === 1 && bt.checks[0].ok === false, `bad key: ${bt.checks[0]?.detail}`);
			expect(!bt.checks[0].detail.includes('sk-wrong-key-123'), 'key not echoed in the error');

			const usage = await usageRecent({ limit: 50 });
			expect(usage.length >= 10, `${usage.length} usage rows logged`);
			done = true;
		} catch (e) {
			log(false, `stopped: ${(e as Error).message}`);
			done = false;
		} finally {
			for (const id of created) await deleteProvider(id).catch(() => {});
			void commands.devLog(`SELFTEST ${done ? 'PASS' : 'FAIL'}`);
		}
	}

	onMount(async () => {
		// Tours would cover the screens the self-tests drive.
		(globalThis as { __kilnSelftest?: boolean }).__kilnSelftest = true;
		const dev = await commands.devStartup();
		if (dev?.selftest?.startsWith('projects:')) {
			const { runProjectsSelftest } = await import('#lib/dev/projectsSelftest.ts');
			const ok = await runProjectsSelftest(dev.selftest.slice('projects:'.length), log);
			void commands.devLog(`SELFTEST ${ok ? 'PASS' : 'FAIL'}`);
		} else if (dev?.selftest?.startsWith('agent:')) {
			const { runAgentSelftest } = await import('#lib/dev/agentSelftest.ts');
			const ok = await runAgentSelftest(dev.selftest.slice('agent:'.length).replace(/\/$/, ''), log);
			void commands.devLog(`SELFTEST ${ok ? 'PASS' : 'FAIL'}`);
		} else if (dev?.selftest) await run(dev.selftest.replace(/\/$/, ''));
		else log(false, 'KILN_DEV_SELFTEST is not set');
	});
</script>

<main class="main">
	<div class="titlebar has-traffic" data-tauri-drag-region><h3>Provider self-test</h3></div>
	<div class="page">
		<div class="page-inner">
			<p class="muted small">{done === null ? 'Running…' : done ? 'PASS' : 'FAIL'}</p>
			{#each lines as l, i (i)}
				<div class="mono small" style:color={l.ok ? 'var(--success)' : 'var(--danger)'}>{l.ok ? '✓' : '✗'} {l.text}</div>
			{/each}
		</div>
	</div>
</main>
