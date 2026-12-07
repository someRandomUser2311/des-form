import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;

async function shot(page: Page, name: string, browser: string) {
	if (SHOTS && browser === 'webkit') await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

/** Typed calls the UI made, as the backend received them (after JSON serialization). */
async function calls(page: Page, cmd: string) {
	return page.evaluate((c) => (window as unknown as { __fake: { calls: { cmd: string; args: Record<string, unknown> }[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);
}

test('first launch onboarding: connect, test, pick a default', async ({ page, browserName }) => {
	await installFakeBackend(page);
	await page.goto('/');
	await expect(page).toHaveURL(/\/onboarding$/);
	await expect(page.getByRole('heading', { name: 'Design with your own models.' })).toBeVisible();
	await shot(page, 'onboarding-1', browserName);
	await page.getByRole('button', { name: 'Get started' }).click();

	await page.getByPlaceholder('http://localhost:4000/v1').fill('http://localhost:4000/v1');
	await page.locator('input[data-secret]').fill('sk-litellm-7f2c9a10');
	// "Allow local network" follows the URL.
	await expect(page.getByRole('checkbox', { name: /Allow local network/ })).toBeChecked();
	await shot(page, 'onboarding-2', browserName);
	await page.getByRole('button', { name: 'Test connection' }).click();

	await expect(page.locator('[data-check="vision"]')).toContainText('Vision works');
	await expect(page.locator('.check-state.ok')).toHaveCount(4);
	await shot(page, 'onboarding-3', browserName);
	await page.getByRole('button', { name: 'Continue' }).click();

	await expect(page.locator('.model-opt.on')).toContainText('fake-gpt');
	await shot(page, 'onboarding-4', browserName);
	await page.getByRole('button', { name: 'Start designing' }).click();
	await expect(page).toHaveURL(/\/$/);

	const [save] = await calls(page, 'save_provider');
	const input = save.args.input as Record<string, unknown>;
	expect(input).toMatchObject({ kind: 'openai', name: 'Local endpoint', allowPrivateNetwork: true, apiKey: 'sk-litellm-7f2c9a10' });
	expect((await calls(page, 'set_default_model'))[0].args.modelId).toBeTruthy();
	expect((await calls(page, 'set_onboarded'))[0].args.done).toBe(true);
});

test('settings: add a provider with a bad key, then fix it', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/settings#providers');
	await expect(page.getByText('No providers yet')).toBeVisible();
	await page.getByRole('button', { name: 'Add provider' }).first().click();
	await page.getByRole('button', { name: 'Azure OpenAI' }).click();
	await page.getByPlaceholder('https://<resource>.openai.azure.com').fill('https://acme-design.openai.azure.com');
	await page.locator('input[data-secret]').fill('bad-key-0000');
	await page.getByPlaceholder('gpt-4.1, gpt-4.1-mini, gpt-4o').fill('gpt-4.1, gpt-4o');
	await page.getByRole('button', { name: 'Add header' }).click();
	await page.getByLabel('Header name').fill('x-team');
	await page.getByLabel('Header value').fill('design');
	await page.getByRole('button', { name: 'Test connection' }).click();
	await expect(page.locator('[data-check="auth"]')).toContainText('rejected the key');
	await shot(page, 'settings-modal-401', browserName);

	// The saved key is never shown again; replacing it sends only the new one.
	const dialog = page.getByRole('dialog');
	await expect(dialog.getByText(/Key stored in .* ••••0000/)).toBeVisible();
	await dialog.getByRole('button', { name: 'Replace' }).click();
	await page.locator('input[data-secret]').fill('good-key-1234');
	await page.getByRole('button', { name: 'Test again' }).click();
	await expect(page.locator('.check-state.ok')).toHaveCount(4);
	await page.getByRole('button', { name: 'Save provider' }).click();

	const card = page.locator('[data-provider="Azure — acme-design"]');
	await expect(card).toContainText('Connected');
	await expect(card).toContainText('2 deployments: gpt-4.1, gpt-4o');
	await expect(card).toContainText('••••1234');
	await shot(page, 'settings-providers', browserName);

	const saves = await calls(page, 'save_provider');
	expect(saves.map((s) => (s.args.input as Record<string, unknown>).apiKey)).toEqual(['bad-key-0000', 'good-key-1234', null]);

	await page.getByRole('button', { name: 'Models' }).click();
	await expect(page.locator('[data-model="gpt-4.1"]')).toBeVisible();
	await page.locator('[data-model="gpt-4.1"]').getByRole('button', { name: 'Edit' }).click();
	await page.getByRole('dialog').locator('.price-in').first().fill('2');
	await page.getByRole('dialog').locator('.price-in').nth(1).fill('8');
	await shot(page, 'settings-model-edit', browserName);
	await page.getByRole('button', { name: 'Save', exact: true }).click();
	await expect(page.locator('[data-model="gpt-4.1"]')).toContainText('$2 · $8');
	await shot(page, 'settings-models', browserName);

	// API: Auto guesses from the name; a hand-picked API is saved as an override.
	const row = page.locator('[data-model="gpt-4.1"]');
	await expect(row.locator('[data-api]')).toHaveAttribute('data-api', 'chatCompletions');
	await row.getByRole('button', { name: 'Edit' }).click();
	const apiSeg = page.getByRole('radiogroup', { name: 'API' });
	await expect(apiSeg.getByRole('radio', { name: 'Auto' })).toHaveAttribute('aria-checked', 'true');
	await apiSeg.getByRole('radio', { name: 'Responses' }).click();
	await page.getByRole('button', { name: 'Save', exact: true }).click();
	await expect(row.locator('[data-api]')).toHaveAttribute('data-api', 'responses');
	await expect(row.locator('[data-api]')).toHaveAttribute('title', /set by you/);
	const updates = await calls(page, 'update_model');
	expect((updates.at(-1)!.args.patch as Record<string, unknown>).apiOverride).toBe('responses');
});

test('scratch chat streams and stops', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/settings#providers');
	await page.getByRole('button', { name: 'Add provider' }).first().click();
	await page.getByPlaceholder('http://localhost:4000/v1').fill('https://llm.example.com/v1');
	await page.locator('input[data-secret]').fill('sk-good-key-99');
	await page.getByRole('button', { name: 'Test connection' }).click();
	await expect(page.locator('.check-state.ok')).toHaveCount(4);
	await page.getByRole('button', { name: 'Save provider' }).click();

	await page.goto('/dev/chat');
	await page.getByPlaceholder(/Message/).fill('hello');
	await page.keyboard.press('Enter');
	await expect(page.locator('.turn.assistant .bubble')).toContainText('This is a streamed');
	await page.getByRole('button', { name: 'Stop' }).click();
	await expect(page.locator('.turn.assistant')).toContainText('Stopped');
	await shot(page, 'scratch-chat', browserName);
	const reply = await page.locator('.turn.assistant .bubble').textContent();
	expect(reply!.split(' ').length).toBeLessThan(18);

	await page.goto('/usage');
	await expect(page.locator('[data-usage-status="cancelled"]')).toHaveCount(1);
	await shot(page, 'usage', browserName);
});
