import { expect, test } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;

test('chat: a run streams, shows its tool rows and can be undone', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await expect(page.locator('.chat-head')).toContainText('fake-agent');

	const box = page.getByLabel('Message the agent');
	await box.fill('Tighten the hero spacing on mobile');
	await box.press('Enter');

	// While it runs: the user bubble, Stop instead of Send.
	await expect(page.locator('.msg-user')).toContainText('Tighten the hero spacing');
	await expect(page.getByRole('button', { name: 'Stop' })).toBeVisible();

	// Done: tool row with its diffstat, markdown reply, title from the Utility model.
	const row = page.locator('.toolcall');
	await expect(row).toHaveCount(1);
	await expect(row).toContainText('Edited');
	await expect(row).toContainText('styles.css');
	await expect(row.locator('.plus')).toHaveText('+1');
	await expect(page.locator('.md strong')).toHaveText('tighter');
	await expect(page.locator('.chat-head')).toContainText('Tighter hero spacing');
	await expect(page.getByRole('button', { name: 'Send' })).toBeVisible();
	await expect(page.locator('.run-foot')).toContainText('2.4k in · 180 out');
	const disk = () =>
		page.evaluate(() => Object.values((window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake.repos)[0].files['styles.css']);
	expect(await disk()).toContain('.hero { padding: 32px 24px; }');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/chat-run.png` });

	// Undo the run from its message.
	await page.locator('.run-foot').getByRole('button', { name: 'Undo' }).click();
	await expect(page.locator('.run-foot')).toContainText('Undone');
	await expect.poll(disk).not.toContain('.hero { padding: 32px 24px; }');

	// Clicking the file opens it in the code view.
	await row.getByRole('button', { name: 'styles.css' }).click();
	await expect(page.getByRole('radio', { name: 'Split' })).toHaveAttribute('aria-checked', 'true');

	// The transcript survives a reload.
	await page.reload();
	await expect(page.locator('.toolcall')).toHaveCount(1);
	await expect(page.locator('.msg-user')).toContainText('Tighten the hero spacing');
});

test('chat: Stop cancels a run', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	const box = page.getByLabel('Message the agent');
	await box.fill('Tighten the hero spacing');
	await box.press('Enter');
	await expect(page.locator('.md').first()).toContainText("I'll");
	await page.getByRole('button', { name: 'Stop' }).click();
	await expect(page.locator('.msg-ai')).toContainText('Stopped.');
	await expect(page.getByRole('button', { name: 'Send' })).toBeVisible();
});
