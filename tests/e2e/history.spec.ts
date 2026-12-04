import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M12 History (HV-1…3, AN-16): the revision timeline, side-by-side / overlay /
 * code diffs, checkpoints, restore and export. Revision pages are served by
 * preview-devserver from `/p/<id>/~r/<revision>/`, and the diffs and changed
 * elements come from the same Rust code as the app's history commands.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/coffee-site');
const ID = 'histcoffee';
const ORIGINAL: Record<string, string> = {
	'index.html': readFileSync(join(FIXTURE, 'index.html'), 'utf8'),
	'styles.css': readFileSync(join(FIXTURE, 'styles.css'), 'utf8')
};
const HEADLINE = 'Small-batch coffee, roasted on Tuesdays.';
const NEW_HEADLINE = 'Roasted Tuesday. In your cup by Friday.';

/** Four revisions: the template, an agent copy edit, a manual style edit and an added section. */
function revisions(now: number) {
	const r2 = { ...ORIGINAL, 'index.html': ORIGINAL['index.html'].replace(HEADLINE, NEW_HEADLINE) };
	const r3 = { ...r2, 'styles.css': ORIGINAL['styles.css'] + '\n.button { border-radius: 999px; }\n' };
	const r4 = {
		...r3,
		'index.html': r3['index.html'].replace('</section>\n    <section id="beans"', '</section>\n    <section class="testimonial"><blockquote>Best beans in town.</blockquote></section>\n    <section id="beans"')
	};
	return [
		{ label: 'Opened', files: ORIGINAL, at: now - 3_600_000, source: 'create' },
		{ label: 'Tightened the hero headline', files: r2, at: now - 3_000_000, source: 'agent', prompt: 'Make the headline punchier.' },
		{ label: 'Edited styles.css', files: r3, at: now - 2_400_000, source: 'code' },
		{ label: 'Added a testimonial', files: r4, at: now - 1_800_000, source: 'agent', prompt: 'Add a short testimonial under the hero.' }
	];
}

async function openHistory(page: Page) {
	await installFakeBackend(page, { onboarded: true, linked: { id: ID, name: 'Ember & Oak', files: ORIGINAL } });
	// Seed the revisions once per test (after the fake backend's own init script).
	await page.addInitScript((revs) => {
		if (window.top !== window || sessionStorage.getItem('hist.seeded')) return;
		sessionStorage.setItem('hist.seeded', '1');
		const w = window as unknown as { __fake: { repos: Record<string, { revs: unknown[]; head: number; files: unknown }> }; __fakePersist: () => void };
		const repo = w.__fake.repos['histcoffee'];
		repo.revs = revs;
		repo.head = revs.length - 1;
		repo.files = { ...(revs.at(-1) as { files: object }).files };
		w.__fakePersist();
	}, revisions(Date.now()));
	await page.goto(`/studio/${ID}/history`);
	await expect(page.getByTestId('rev-count')).toHaveText('4');
}

const rev = (page: Page, n: number) => page.locator(`.rev[data-rev="${ID}-r${n - 1}"]`);
const after = (page: Page) => page.frameLocator('[data-side="after"] iframe');
const before = (page: Page) => page.frameLocator('[data-side="before"] iframe');

test.describe('History', () => {
	test('lists revisions and compares one with the previous, side by side and as a code diff', async ({ page }) => {
		await openHistory(page);
		// Newest first, the current one tagged, grouped by day.
		await expect(page.locator('.rev').first()).toContainText('Added a testimonial');
		await expect(rev(page, 4)).toContainText('Current');
		await expect(page.locator('.day').first()).toHaveText('Today');
		await page.getByRole('radio', { name: 'Agent' }).click();
		await expect(page.locator('.rev')).toHaveCount(2);
		await page.getByRole('radio', { name: 'Manual' }).click();
		await expect(page.locator('.rev')).toHaveCount(1);
		await expect(page.locator('.rev')).toContainText('styles.css');
		await page.getByRole('radio', { name: 'All' }).click();

		// The agent edit: its prompt, and both versions served from the revision store.
		await rev(page, 2).click();
		await expect(page.getByTestId('rev-detail')).toContainText('Make the headline punchier.');
		await expect(page.locator('[data-side="before"] iframe')).toHaveAttribute('src', new RegExp(`/p/${ID}/~r/${ID}-r0/index\\.html`));
		await expect(before(page).locator('h1.title')).toHaveText(HEADLINE);
		await expect(after(page).locator('h1.title')).toHaveText(NEW_HEADLINE);
		// Only the headline is outlined, on both sides.
		await expect(page.locator('[data-side="after"] [data-mark="changed"]')).toHaveCount(1);
		await expect(page.locator('[data-side="before"] [data-mark="changed"]')).toHaveCount(1);
		const mark = (await page.locator('[data-side="after"] [data-mark="changed"]').boundingBox())!;
		const frame = (await page.locator('[data-side="after"] iframe').boundingBox())!;
		const h1 = (await after(page).locator('h1.title').boundingBox())!;
		expect(Math.abs(mark.y - h1.y)).toBeLessThan(2);
		expect(mark.y).toBeGreaterThan(frame.y);

		// Code diff: the headline line, removed and added.
		await page.getByRole('radio', { name: 'Code diff' }).click();
		const diff = page.locator('.diff[data-file="index.html"]');
		await expect(diff.locator('.dl.del')).toContainText(HEADLINE);
		await expect(diff.locator('.dl.add')).toContainText(NEW_HEADLINE);
		await expect(diff.locator('.diff-head')).toContainText('+1');
		await expect(page.locator('.diff')).toHaveCount(1);

		// The added section shows as added; compare with the current version.
		await rev(page, 4).click();
		await page.getByRole('radio', { name: 'Side by side' }).click();
		await expect(page.locator('[data-side="after"] [data-mark="added"]')).toHaveCount(1);
		await expect(page.locator('[data-side="after"] [data-mark="added"]')).toContainText('Added');
		await rev(page, 1).click();
		await expect(page.getByTestId('stage')).toContainText('nothing to compare');
		await page.getByLabel('Compare with').selectOption('current');
		await page.getByRole('radio', { name: 'Code diff' }).click();
		await expect(page.locator('.diff')).toHaveCount(2);
		await expect(page.getByTestId('stage')).toContainText('Comparing r1 → r4');
	});

	test('overlay view, checkpoints, restore and export', async ({ page }) => {
		await openHistory(page);
		await rev(page, 2).click();
		await page.getByRole('radio', { name: 'Overlay' }).click();
		const handle = page.getByRole('slider', { name: 'Before and after split' });
		await expect(handle).toHaveAttribute('aria-valuenow', '50');
		await handle.focus();
		await page.keyboard.press('ArrowRight');
		await expect(handle).toHaveAttribute('aria-valuenow', '54');
		await expect.poll(() => page.getByTestId('overlay-after').evaluate((e) => getComputedStyle(e).clipPath)).toContain('54%');

		// Name the current version.
		await rev(page, 4).click();
		await expect(page.getByRole('button', { name: 'Restore this version' })).toBeDisabled();
		await page.getByRole('button', { name: 'Create checkpoint' }).click();
		await page.getByLabel('Name').fill('Client review v1');
		await page.getByLabel(/Note/).fill('Sent on Monday.');
		await page.getByRole('dialog').getByRole('button', { name: 'Create checkpoint' }).click();
		await expect(page.getByText('Checkpoint “Client review v1” created')).toBeVisible();
		await expect(rev(page, 4)).toContainText('Client review v1');
		await expect(page.getByTestId('rev-detail')).toContainText('Sent on Monday.');
		await page.getByRole('radio', { name: 'Checkpoints' }).click();
		await expect(page.locator('.rev')).toHaveCount(1);
		await page.getByRole('radio', { name: 'All' }).click();

		// Restore the first revision: a new revision on top, the checkpoint kept.
		await rev(page, 1).click();
		await page.getByRole('button', { name: 'Restore this version' }).click();
		await expect(page.getByRole('dialog')).toContainText('nothing is lost');
		await page.getByRole('dialog').getByRole('button', { name: 'Restore' }).click();
		await expect(page.getByText('Restored r1 as a new revision')).toBeVisible();
		await expect(page.getByTestId('rev-count')).toHaveText('5');
		await expect(rev(page, 5)).toContainText('Current');
		await expect(rev(page, 5)).toContainText('Restored revision 1');
		await expect(rev(page, 4)).toContainText('Client review v1');
		const files = await page.evaluate(() => (window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake.repos['histcoffee'].files['index.html']);
		expect(files).toContain(HEADLINE);
		// The checkpoint is offered as something to compare with.
		await expect(page.getByLabel('Compare with').locator('option', { hasText: 'Checkpoint: Client review v1' })).toHaveCount(1);

		// Export an older revision as a ZIP.
		await rev(page, 3).click();
		await page.getByRole('button', { name: 'Export this version' }).click();
		await page.getByLabel(/ZIP/).check();
		await page.getByRole('dialog').getByRole('button', { name: 'Export…' }).click();
		await expect(page.getByText(/Exported r3 to \/Users\/test\/Desktop\/ember-oak-r3\.zip/)).toBeVisible();
		const call = await page.evaluate(() => (window as unknown as { __fake: { calls: { cmd: string; args: Record<string, unknown> }[] } }).__fake.calls.find((c) => c.cmd === 'history_export'));
		expect(call?.args).toMatchObject({ revisionId: `${ID}-r2`, format: 'zip' });
	});

	test('the Studio opens History, and Esc goes back', async ({ page }) => {
		await openHistory(page);
		await page.keyboard.press('Escape');
		await expect(page).toHaveURL(new RegExp(`/studio/${ID}$`));
		await page.getByRole('button', { name: 'History' }).click();
		await expect(page).toHaveURL(new RegExp(`/studio/${ID}/history$`));
		await expect(page.getByTestId('rev-count')).toHaveText('4');
	});
});
