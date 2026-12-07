import { describe, expect, it } from 'vitest';
import { ago, looksPrivate, tokens, usd, usageTokens } from './format.ts';
import type { UsageRow } from '#lib/ipc/llm.ts';

describe('format', () => {
	it('abbreviates token counts', () => {
		expect(tokens(128_000)).toBe('128K');
		expect(tokens(1_000_000)).toBe('1M');
		expect(tokens(1_047_576)).toBe('1M');
		expect(tokens(1_500_000)).toBe('1.5M');
		expect(tokens(512)).toBe('512');
		expect(tokens(null)).toBe('—');
	});

	it('formats money and times', () => {
		expect(usd(0.0012)).toBe('$0.0012');
		expect(usd(1.5)).toBe('$1.50');
		const now = new Date(2026, 11, 2, 12, 0).getTime();
		expect(ago(now - 10_000, now)).toBe('just now');
		expect(ago(now - 4 * 60_000, now)).toBe('4 min ago');
		expect(ago(new Date(2026, 11, 2, 9, 12).getTime(), now)).toBe('today 09:12');
		expect(ago(new Date(2026, 11, 1, 18, 40).getTime(), now)).toBe('yesterday 18:40');
	});

	it('spots private endpoints', () => {
		const yes = [
			'http://localhost:4000/v1',
			'http://127.0.0.1:4000',
			'http://10.0.0.5/v1',
			'http://192.168.1.2',
			'http://[::1]:8080',
			'http://172.20.1.1',
			'http://ollama.local:11434/v1'
		];
		for (const u of yes) expect(looksPrivate(u), u).toBe(true);
		for (const u of ['https://api.openai.com/v1', 'https://res.openai.azure.com', 'http://172.32.0.1', 'nonsense']) {
			expect(looksPrivate(u), u).toBe(false);
		}
	});

	it('labels estimated usage', () => {
		const base = { promptTokens: 1204, completionTokens: 88, estimated: false } as UsageRow;
		expect(usageTokens(base)).toBe('1,204 in · 88 out');
		expect(usageTokens({ ...base, estimated: true })).toBe('1,204 in · 88 out est.');
	});
});

import { guessApi } from './format.ts';

describe('guessApi', () => {
	it('matches the Rust guess', () => {
		for (const m of ['gpt-6-luna', 'gpt-5', 'o3-mini', 'o1', 'azure/gpt-5-mini', 'gpt-5.1-codex']) expect(guessApi(m)).toBe('responses');
		for (const m of ['gpt-4o', 'gpt-4.1-mini', 'claude-sonnet', 'llama-3.3-70b', 'omni', 'qwen2.5']) expect(guessApi(m)).toBe('chatCompletions');
	});
});
