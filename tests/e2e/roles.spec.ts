import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;
type Call = { cmd: string; args: Record<string, unknown> };
const calls = (page: Page, cmd: string): Promise<Call[]> =>
	page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);

async function openStudio(page: Page) {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await expect(page.locator('.chat-head')).toContainText('fake-agent');
}

async function sendMessage(page: Page, text: string) {
	const box = page.getByLabel('Message the agent');
	await box.fill(text);
	await box.press('Enter');
	await expect(page.getByRole('button', { name: 'Send' })).toBeVisible({ timeout: 10_000 });
}

test('roles: Auto shows its route; a pinned Editor stops and offers Escalate', async ({ page, browserName }) => {
	await openStudio(page);
	const menuBtn = page.getByRole('button', { name: 'Who handles this message' });
	await page.getByLabel('Message the agent').fill('Tighten the hero spacing');
	await expect(menuBtn).toContainText('Auto');
	await expect(menuBtn).toContainText('→ Design lead');

	await sendMessage(page, 'Tighten the hero spacing');
	const first = page.locator('.msg-ai').first();
	await expect(first.locator('.who .role-chip')).toHaveText('Design lead');
	await expect(first.locator('.who')).toContainText('Auto: new brief');

	// Pin the Editor for one message.
	await menuBtn.click();
	await expect(page.getByRole('menuitemradio', { name: /Auto/ })).toContainText('Now: Design lead (open-ended request)');
	await page.getByRole('menuitemradio', { name: /Editor/ }).click();
	await expect(menuBtn.locator('.role-chip')).toHaveText('Editor');
	await expect(menuBtn).toContainText('fake-mini');
	await sendMessage(page, 'Add a pricing section [escalate]');

	const second = page.locator('.msg-ai').nth(1);
	await expect(second.locator('.who .role-chip')).toHaveText('Editor');
	await expect(second.locator('.who')).toContainText('fake-mini');
	await expect(second.locator('.who')).toContainText('Chosen in the menu');
	await expect(second.locator('.escalate')).toContainText('The Editor stopped');
	// The pin was for one message only.
	await expect(menuBtn).toContainText('Auto');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/roles-escalate.png` });

	await second.getByRole('button', { name: 'Escalate to Design lead' }).click();
	const third = page.locator('.msg-ai').nth(2);
	await expect(third.locator('.who .role-chip')).toHaveText('Design lead');
	await expect(third.locator('.who')).toContainText('escalated from the Editor');
	await expect(page.locator('.msg-user').nth(2)).toContainText('Escalated from the Editor');
	const sends = await calls(page, 'agent_send');
	expect((sends[2].args.request as Record<string, unknown>).escalatedFrom).toBeTruthy();
});

test('roles: an image for a model without vision goes through Vision first', async ({ page, browserName }) => {
	await openStudio(page);
	await sendMessage(page, 'Tighten the hero spacing');
	await page.locator('input[type=file]').setInputFiles({
		name: 'pricing.png',
		mimeType: 'image/png',
		buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
	});
	await expect(page.locator('.composer-ctx')).toContainText('pricing.png');
	await page.getByLabel('Message the agent').fill('Make the plans look like this');
	await expect(page.locator('.composer .hint')).toContainText('Vision · fake-eyes reads the images first');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/roles-image-composer.png` });
	await page.getByLabel('Message the agent').press('Enter');

	const turn = page.locator('.msg-ai').nth(1);
	const vision = turn.locator('.vision-step');
	await expect(vision).toContainText('fake-eyes');
	await expect(vision).toContainText('read 1 image');
	await vision.locator('summary').click();
	await expect(vision.locator('strong')).toHaveText('three');
	await expect(page.locator('.msg-user').nth(1)).toContainText('pricing.png');
	await expect(page.locator('.composer-ctx')).toHaveCount(0);
	const [, send] = await calls(page, 'agent_send');
	const images = (send.args.request as { images: { name: string; dataUrl: string }[] }).images;
	expect(images[0].name).toBe('pricing.png');
	expect(images[0].dataUrl).toMatch(/^data:image\/png;base64,/);
});

test('roles: project overrides and Settings → Model roles', async ({ page, browserName }) => {
	await openStudio(page);
	await page.getByRole('button', { name: 'Who handles this message' }).click();
	await page.getByRole('button', { name: 'Model roles for this project…' }).click();
	const dialog = page.getByRole('dialog');
	await expect(dialog).toContainText('Model roles for this project');
	await expect(dialog.getByLabel('Editor model for this project')).toHaveValue('');
	await dialog.getByLabel('Editor model for this project').selectOption({ label: 'fake-eyes' });
	await expect(dialog).toContainText('project override');
	const [set] = await calls(page, 'set_role_model');
	expect(set.args).toMatchObject({ role: 'editor', modelId: expect.any(String) });
	expect(set.args.projectId).toBeTruthy();
	await dialog.getByRole('button', { name: 'Done' }).click();

	await page.goto('/settings#roles');
	await expect(page.getByRole('heading', { name: 'Model roles' })).toBeVisible();
	await expect(page.getByLabel('Editor model', { exact: true })).toHaveValue(/id\d+/);
	await expect(page.locator('.role-card', { hasText: 'Motion' })).toContainText('same as Design lead');
	await page.getByLabel('Editor model', { exact: true }).selectOption({ label: 'Same as Design lead' });
	await expect(page.locator('.role-card', { hasText: 'Editor' }).first()).toContainText('fake-agent (same as Design lead)');
	await page.locator('label.switch:has(input[aria-label="Plan then apply"])').click();
	await expect(page.getByLabel('Plan then apply')).toBeChecked();
	await expect.poll(async () => (await calls(page, 'set_routing')).at(-1)?.args.routing).toMatchObject({ planApply: true });
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/settings-roles.png`, fullPage: true });
});
test('a run that would change manual edits asks first; Keep my edits sends the choice', async ({ page }) => {
	await openStudio(page);
	await sendMessage(page, 'Reword the headline [overwrite]');
	const ask = page.getByTestId('overwrite-ask');
	await expect(ask).toContainText('The agent wants to change your manual edits: text of h1.title.');
	await ask.getByRole('button', { name: 'Keep my edits' }).click();
	await expect(page.locator('.msg-user').nth(1)).toContainText('Keep my manual edits (text of h1.title)');
	const sends = await calls(page, 'agent_send');
	expect((sends[1].args.request as Record<string, unknown>).manualEdits).toBe('keep');
	// The second run finished normally; the question is gone from the last turn.
	await expect(page.locator('.msg-ai').nth(1)).toContainText('tighten the spacing');
	await expect(ask.getByRole('button')).toHaveCount(0);
});
