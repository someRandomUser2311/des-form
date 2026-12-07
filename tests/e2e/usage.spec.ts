import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M14 Usage page, soft limit, usage-log retention and the Storage panel. The
 * fake backend seeds 20 days of agent calls plus one of each odd case today.
 */

const SHOTS = process.env.KILN_SHOTS;

type Call = { cmd: string; args: Record<string, unknown> };
const calls = (page: Page, cmd: string): Promise<Call[]> =>
	page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);

test('usage: ranges, filters, chart table, breakdowns, log paging and the detail drawer', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedUsage: true });
	await page.goto('/usage');
	const requests = page.getByTestId('kpi-requests');
	await expect(requests).toHaveText('64');
	await expect(page.getByTestId('kpi-cost')).toHaveText('$6.61');
	await expect(page.getByTestId('usage-chart')).toBeVisible();
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/usage.png`, fullPage: true });

	const range = page.getByRole('radiogroup', { name: 'Range' });
	await range.getByRole('radio', { name: '7 days' }).click();
	await expect(requests).toHaveText('25');
	await range.getByRole('radio', { name: '90 days' }).click();
	await expect(requests).toHaveText('66');
	await range.getByRole('radio', { name: '30 days' }).click();

	// The chart as a table: one row per day.
	await page.getByRole('radio', { name: 'Table' }).click();
	await expect(page.getByTestId('day-table').locator('tbody tr')).toHaveCount(30);
	await page.getByRole('radio', { name: 'Chart' }).click();

	// Filters: a chat needs a project first.
	const chat = page.getByLabel('Chat', { exact: true });
	await expect(chat).toBeDisabled();
	await page.getByLabel('Project', { exact: true }).selectOption({ label: 'Q4 board deck' });
	await expect(requests).toHaveText('20');
	await expect(chat).toBeEnabled();
	await expect(page.getByTestId('project-chats')).toContainText('Deck outline');
	await page.getByRole('button', { name: 'Clear filters' }).click();
	await expect(requests).toHaveText('64');
	await page.getByLabel('Role', { exact: true }).selectOption({ label: 'Design lead' });
	await expect(requests).toHaveText('21');
	await page.getByLabel('Model', { exact: true }).selectOption('claude-sonnet · Local LiteLLM');
	await expect(requests).toHaveText('21');
	await page.getByRole('button', { name: 'Clear filters' }).click();

	// Breakdowns; a project row filters the page.
	await expect(page.getByTestId('bd-model').locator('tbody tr')).toHaveCount(5);
	await expect(page.getByTestId('bd-model')).toContainText('no price set');
	await page.getByRole('tab', { name: 'By role' }).click();
	await expect(page.getByTestId('bd-role').locator('tbody tr')).toHaveCount(4);
	await page.getByRole('tab', { name: 'By project' }).click();
	await page.getByTestId('bd-project').locator('tr', { hasText: 'Fieldnote landing page' }).click();
	await expect(requests).toHaveText('44');
	await expect(page.getByLabel('Project', { exact: true })).toHaveValue('up1');
	await page.getByRole('button', { name: 'Clear filters' }).click();

	// The log pages 20 at a time.
	const info = page.getByTestId('pager-info');
	await expect(info).toHaveText('1–20 of 64 requests');
	await expect(page.getByTestId('usage-log').locator('tbody tr')).toHaveCount(20);
	await page.getByRole('button', { name: 'Older' }).click();
	await expect(info).toHaveText('21–40 of 64 requests');
	await page.getByRole('button', { name: 'Newer' }).click();
	await expect(info).toHaveText('1–20 of 64 requests');

	// Details: the 401 explains itself.
	await page.locator('[data-usage-status="error"]').click();
	const drawer = page.getByTestId('usage-drawer');
	await expect(drawer).toHaveAttribute('aria-hidden', 'false');
	await expect(drawer).toContainText('was rejected');
	await expect(drawer).toContainText('Azure — sandbox');
	await drawer.getByRole('button', { name: 'Close' }).click();
	await page.locator('[data-usage-status="cancelled"]').click();
	await expect(drawer).toContainText('You stopped this run');
	await page.waitForTimeout(300);
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/usage-drawer.png` });
});

test('usage: CSV export uses the filters', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedUsage: true });
	await page.goto('/usage');
	await page.getByLabel('Project', { exact: true }).selectOption({ label: 'Fieldnote landing page' });
	await page.getByLabel('Role', { exact: true }).selectOption({ label: 'Editor' });
	await page.getByRole('button', { name: 'Export CSV' }).click();
	await expect(page.getByText(/Exported 21 requests to kiln-usage-.*\.csv/)).toBeVisible();
	const [csv] = await calls(page, 'usage_export_csv');
	expect(csv.args.query).toMatchObject({ days: 30, projectId: 'up1', role: 'editor', model: null });
	expect(String(csv.args.path)).toMatch(/kiln-usage-\d{4}-\d\d-\d\d\.csv$/);
});

test('soft limit: set it, see the bar, get one warning', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedUsage: true });
	await page.goto('/usage');
	const card = page.getByTestId('budget');
	await expect(card).toContainText('No limit set');
	await card.getByRole('button', { name: 'Set' }).click();
	const modal = page.getByRole('dialog', { name: 'Soft limit' });
	await modal.getByLabel('Limit in dollars').fill('5');
	await modal.getByRole('button', { name: 'Save' }).click();
	await expect(modal).toBeHidden();
	await expect(page.getByTestId('budget-used')).toHaveText('$6.61');
	expect((await calls(page, 'usage_set_settings')).at(-1)!.args.settings).toMatchObject({ budget: { limitUsd: 5, perProject: false, warnPct: 80 } });

	// The app warns once (a few seconds after start), not on every check.
	await page.evaluate(() => localStorage.removeItem('kiln.budget.warned'));
	await page.reload();
	await expect(page.getByText(/You've used \$6\.61 of the \$5\.00 soft limit/)).toBeVisible({ timeout: 8000 });
	await page.evaluate(() => window.dispatchEvent(new Event('focus')));
	await page.waitForTimeout(500);
	await expect(page.getByText(/of the \$5\.00 soft limit/)).toHaveCount(0, { timeout: 9000 });

	// Per project, then removed.
	await page.getByTestId('budget').getByRole('button', { name: 'Edit' }).click();
	await modal.getByLabel('Scope').selectOption({ label: 'Per project (each)' });
	await modal.getByRole('button', { name: 'Save' }).click();
	await expect(page.getByTestId('budget')).toContainText('Fieldnote landing page');
	await page.getByTestId('budget').getByRole('button', { name: 'Edit' }).click();
	await modal.getByRole('button', { name: 'Remove limit' }).click();
	await expect(page.getByTestId('budget')).toContainText('No limit set');
});

test('settings: usage-log retention, clearing logs and storage clean-up', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedUsage: true });
	await page.goto('/settings#privacy');
	const logs = page.getByTestId('usage-logs');
	await logs.getByLabel('Keep usage logs for').selectOption({ label: '3 months' });
	await expect(page.getByText('Usage logs kept for 3 months; older rows removed')).toBeVisible();
	expect((await calls(page, 'usage_set_settings')).at(-1)!.args.settings).toMatchObject({ retentionMonths: 3 });

	await logs.getByRole('button', { name: 'Clear…' }).click();
	const modal = page.getByRole('dialog', { name: 'Clear usage logs?' });
	await expect(modal).toContainText('deletes 66 recorded requests');
	await modal.getByLabel('Export a CSV first').check();
	await modal.getByRole('button', { name: 'Delete logs' }).click();
	await expect(page.getByText('Usage logs cleared (66 requests)')).toBeVisible();
	const [csv] = await calls(page, 'usage_export_csv');
	expect(csv.args.query).toMatchObject({ days: 0 });
	expect(await calls(page, 'usage_clear')).toHaveLength(1);

	await page.getByRole('button', { name: 'Storage' }).click();
	const storage = page.getByTestId('storage');
	await expect(storage).toContainText('~/Documents/Kiln Projects');
	await expect(page.getByTestId('storage-total')).toHaveText('1.22 GB');
	await expect(page.getByTestId('storage-unused')).toContainText('3 files');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/settings-storage.png` });
	await storage.getByRole('button', { name: 'Clean up' }).click();
	await expect(page.getByText(/Removed 3 unused files/)).toBeVisible();
	await expect(page.getByTestId('storage-unused')).toContainText('Every stored file belongs to a revision.');
	await storage.getByRole('button', { name: 'Reveal in Finder' }).first().click();
	expect((await calls(page, 'storage_reveal'))[0].args).toMatchObject({ which: 'projects' });

	// The encrypted API key file: move it to a chosen folder and back.
	const keys = page.getByTestId('secrets-file');
	await expect(keys).toContainText('~/Library/Application Support/com.kiln.app/secrets.json');
	await expect(keys.getByRole('button', { name: 'Use default' })).toHaveCount(0);
	await page.evaluate(() => ((window as unknown as { __fake: { nextFolder: string } }).__fake.nextFolder = '/Users/test/Secure'));
	await keys.getByRole('button', { name: 'Change folder…' }).click();
	await expect(page.getByText('API keys moved to ~/Secure/secrets.json')).toBeVisible();
	await expect(keys).toContainText('~/Secure/secrets.json');
	await keys.getByRole('button', { name: 'Use default' }).click();
	await expect(keys).toContainText('com.kiln.app/secrets.json');
	expect((await calls(page, 'set_secrets_dir')).map((c) => c.args.dir)).toEqual(['/Users/test/Secure', null]);

	await page.goto('/usage');
	await expect(page.getByText('No requests yet')).toBeVisible();
});
