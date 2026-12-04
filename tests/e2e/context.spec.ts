import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;

type Fake = { ctxPerMessage: number; agentSettings: Record<string, unknown>; compactions: Record<string, { undoneAt: number | null }[]> };
const setPerMessage = (page: Page, n: number) => page.evaluate((n) => ((window as unknown as { __fake: Fake }).__fake.ctxPerMessage = n), n);

async function openStudio(page: Page) {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await expect(page.locator('.chat-head')).toContainText('fake-agent');
}

async function run(page: Page, text: string) {
	const box = page.getByLabel('Message the agent');
	await box.fill(text);
	await box.press('Enter');
	await expect(page.getByRole('button', { name: 'Send' })).toBeVisible();
	await expect(page.locator('.run-foot').last()).toContainText('2.4k in');
}

/** Re-measure: the meter follows the composer. */
async function nudge(page: Page, text: string) {
	await page.getByLabel('Message the agent').fill(text);
}

const meter = (page: Page) => page.getByRole('button', { name: /Context used by the next request/ });

test('context: meter levels, breakdown, compact, undo and the usage drawer', async ({ page, browserName }) => {
	await openStudio(page);
	await expect(meter(page)).toContainText('<1%');

	await run(page, 'Tighten the hero spacing');
	await run(page, 'Make the cards rounder');

	// Each run is 3 messages: 1200 + 6 × 16k = 97.2k of the Design lead's 200k.
	await setPerMessage(page, 16_000);
	await nudge(page, 'a');
	await expect(meter(page)).toContainText('49%');
	await expect(meter(page)).not.toHaveClass(/warn|danger/);

	// 1200 + 6 × 24k = 145.2k: amber at 70%.
	await setPerMessage(page, 24_000);
	await nudge(page, 'ab');
	await expect(meter(page)).toContainText('73%');
	await expect(meter(page)).toHaveClass(/warn/);

	// The Editor's window is 128k: the same tokens are past 100% there (CX-3).
	await page.getByRole('button', { name: 'Who handles this message' }).click();
	await page.getByRole('menuitemradio', { name: /Editor/ }).click();
	await expect(meter(page)).toHaveClass(/danger/);
	await page.getByRole('button', { name: 'Who handles this message' }).click();
	await page.getByRole('menuitemradio', { name: /Auto/ }).click();
	await expect(meter(page)).toContainText('73%');

	// The breakdown.
	await meter(page).click();
	const pop = page.getByLabel('Context breakdown');
	await expect(pop).toContainText('Context for the next request');
	await expect(pop).toContainText('145k');
	await expect(pop).toContainText('/ 200k');
	await expect(pop).toContainText('System prompt & tools');
	await expect(pop).toContainText('Design system (Editorial)');
	await expect(pop).toContainText('Chat history');
	await expect(pop).toContainText('Reserved for the reply');
	await expect(pop).toContainText('Auto-compact at 85%');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/context-meter.png` });

	// Compact now: the first turn is folded into a summary.
	await pop.getByRole('button', { name: 'Compact now' }).click();
	const divider = page.locator('.compacted[data-compaction]');
	await expect(divider).toContainText('Context compacted');
	await expect(divider).toContainText('145k → 74.1k');
	await expect(page.locator('.msg-user').first()).toHaveClass(/old/);
	await expect(page.locator('.msg-user').last()).not.toHaveClass(/old/);
	await divider.getByText('Summary sent instead').click();
	await expect(divider.locator('.summary')).toContainText('Decisions made');
	await expect(meter(page)).toContainText('37%');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/context-compacted.png` });

	// Undo puts the full history back.
	await divider.getByRole('button', { name: 'Undo compaction' }).click();
	await expect(page.locator('.compacted[data-compaction]')).toHaveCount(0);
	await expect(page.locator('.msg-user.old')).toHaveCount(0);
	await expect(meter(page)).toContainText('73%');

	// This chat's usage: 2 runs × 2 requests and the compaction call.
	await page.getByRole('button', { name: 'Usage for this chat' }).click();
	const drawer = page.getByRole('dialog', { name: 'Usage for this chat' });
	await expect(drawer.locator('[data-kpi="requests"] b')).toHaveText('5');
	await expect(drawer.locator('[data-kpi="requests"]')).toContainText('2 retried');
	await expect(drawer.locator('[data-kpi="tokens"] b')).toHaveText('8.5k');
	await expect(drawer.locator('[data-kpi="cost"] b')).toHaveText('<$0.01');
	await expect(drawer.locator('[data-kpi="compactions"] b')).toHaveText('0');
	await expect(drawer.locator('.by-role')).toHaveCount(2);
	await expect(drawer.locator('tbody tr')).toHaveCount(5);
	await expect(drawer.locator('tbody')).toContainText('Utility');
	await expect(drawer).toBeInViewport({ ratio: 1 });
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/chat-usage.png` });
	await drawer.getByRole('button', { name: 'Close' }).click();
	await expect(drawer).not.toBeInViewport();
});

test('context: auto-compacts at 85% before the run', async ({ page }) => {
	await openStudio(page);
	await run(page, 'Tighten the hero spacing');
	await run(page, 'Make the cards rounder');

	// 1200 + 6 × 29k = 175.2k = 87.6%; the new message takes it past 85%.
	await setPerMessage(page, 29_000);
	await nudge(page, 'x');
	await expect(meter(page)).toContainText('88%');

	await run(page, 'Add a footer');
	const divider = page.locator('.compacted[data-compaction]');
	await expect(divider).toContainText('Auto-compacted at 85%');
	await expect(page.locator('.msg-user').first()).toHaveClass(/old/);
	await expect(page.locator('.msg-user')).toHaveCount(3);
	await expect(page.locator('.msg-user').last()).toContainText('Add a footer');

	// Survives a reload: the divider and the dimmed turn come back from the transcript.
	await page.reload();
	await expect(page.locator('.compacted[data-compaction]')).toContainText('Auto-compacted at 85%');
	await expect(page.locator('.msg-user.old')).toHaveCount(1);
});

test('settings: agent limits and compaction', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/settings#agent');
	await expect(page.getByRole('heading', { name: 'Agent' })).toBeVisible();
	await page.getByLabel('Max steps per run').fill('30');
	await page.getByLabel('Max steps per run').press('Tab');
	await page.getByLabel('Turns kept word for word').fill('2');
	await page.getByLabel('Turns kept word for word').press('Tab');
	await page.locator('label.switch:has(input[aria-label="Auto-compact"])').click();
	await expect(page.getByLabel('Compact at')).toBeDisabled();
	const s = () => page.evaluate(() => (window as unknown as { __fake: Fake }).__fake.agentSettings);
	await expect.poll(s).toMatchObject({ maxSteps: 30, keepTurns: 2, autoCompact: false });
	await expect(page.getByText(/Utility · fake-/)).toBeVisible();
});
