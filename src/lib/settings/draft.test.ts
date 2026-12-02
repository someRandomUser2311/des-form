import { describe, expect, it } from 'vitest';
import { defaultName, draftFrom, emptyDraft, modelList, syncPrivate, toInput, validate } from './draft.ts';
import type { ProviderRow } from '#lib/ipc/llm.ts';

describe('provider draft', () => {
	it('guesses "Allow local network" from the URL until touched', () => {
		const d = emptyDraft();
		d.baseUrl = 'http://localhost:4000/v1';
		syncPrivate(d);
		expect(d.allowPrivateNetwork).toBe(true);
		d.privateTouched = true;
		d.allowPrivateNetwork = false;
		d.baseUrl = 'http://127.0.0.1:4000';
		syncPrivate(d);
		expect(d.allowPrivateNetwork).toBe(false);
	});

	it('validates', () => {
		const d = emptyDraft();
		expect(validate(d)).toMatch(/base URL/);
		d.baseUrl = 'http://litellm.example.com/v1';
		expect(validate(d)).toMatch(/Plain http/);
		d.baseUrl = 'https://litellm.example.com/v1';
		expect(validate(d)).toBeNull();
		d.headers.push({ name: 'x-team', value: '', secret: false, stored: false });
		expect(validate(d)).toMatch(/no value/);
		d.headers[0].value = 'design';
		d.headers.push({ name: 'X-Team', value: 'b', secret: false, stored: false });
		expect(validate(d)).toMatch(/twice/);

		const a = emptyDraft('azure');
		a.baseUrl = 'https://res.openai.azure.com';
		expect(validate(a)).toMatch(/API key/);
		a.apiKey = 'k';
		expect(validate(a)).toMatch(/deployment/);
		a.models = 'gpt-4o, gpt-4o-mini,gpt-4o';
		expect(validate(a)).toBeNull();
		expect(modelList(a)).toEqual(['gpt-4o', 'gpt-4o-mini']);
	});

	it('keeps stored secrets unless replaced', () => {
		const row = {
			id: 'p1',
			kind: 'openai',
			name: 'LiteLLM',
			baseUrl: 'https://l.example.com/v1',
			azureApiVersion: null,
			azureV1Route: false,
			headers: [
				{ name: 'x-team', secret: false, value: 'design' },
				{ name: 'x-key', secret: true, value: null }
			],
			allowPrivateNetwork: false,
			keyHint: '3f9a',
			lastTest: null,
			createdAt: 1,
			updatedAt: 1
		} as unknown as ProviderRow;
		const d = draftFrom(row);
		expect(validate(d)).toBeNull();
		const input = toInput(d);
		expect(input.apiKey).toBeNull();
		expect(input.headers).toEqual([
			{ name: 'x-team', secret: false, value: 'design' },
			{ name: 'x-key', secret: true, value: null }
		]);
		d.keepKey = false;
		d.apiKey = '  sk-new  ';
		expect(toInput(d).apiKey).toBe('sk-new');
	});

	it('names providers from the URL', () => {
		const d = emptyDraft('azure');
		d.baseUrl = 'https://acme-design.openai.azure.com';
		expect(defaultName(d)).toBe('Azure — acme-design');
		const o = emptyDraft();
		o.baseUrl = 'http://localhost:4000/v1';
		expect(defaultName(o)).toBe('Local endpoint');
	});
});
