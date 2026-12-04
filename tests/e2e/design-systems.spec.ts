import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M13 design systems and decks. The library runs the real Rust code in
 * preview-devserver (a folder per test), and projects created from a template
 * are served from their files, so the deck's slides come from the real bridge.
 */

const SHOTS = process.env.KILN_SHOTS;

type Call = { cmd: string; args: Record<string, unknown> };
const calls = (page: Page, cmd: string): Promise<Call[]> =>
	page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);
const setFolder = (page: Page, path: string) =>
	page.evaluate((p) => ((window as unknown as { __fake: { nextFolder: string } }).__fake.nextFolder = p), path);

const TOKENS = `:root {
	--color-bg: #0b1d2a;
	--color-surface: #12293a;
	--color-surface-2: #1a3449;
	--color-text: #e8f1f7;
	--color-muted: #9bb3c4;
	--color-border: #24435a;
	--color-accent: #ff8a3d;
	--color-accent-contrast: #1a0d04;
	--color-accent-soft: #3a2a20;
	--font-display: Georgia, serif;
	--font-body: system-ui, sans-serif;
	--text-base: 1rem;
	--text-4xl: 3rem;
	--space-4: 16px;
	--radius-md: 12px;
}
`;

/** A design-system folder as a user would have it: a guide, tokens and an asset. */
function harborFolder() {
	const dir = join(mkdtempSync(join(tmpdir(), 'kiln-ds-')), 'harbor-ds');
	mkdirSync(join(dir, 'assets'), { recursive: true });
	writeFileSync(join(dir, 'DESIGN.md'), '# Harbor\n\nDeep navy surfaces with a warm signal orange.\n\n## Color\n\nUse the accent for one action per screen.\n\n## Type\n\nGeorgia for display, the system font for body.\n');
	writeFileSync(join(dir, 'tokens.css'), TOKENS);
	writeFileSync(join(dir, 'assets/logo.svg'), '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>');
	return dir;
}

test('browse: filters, search and a detail page with every tab', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/design-systems');
	const cards = page.locator('[data-ds]');
	await expect(cards).toHaveCount(5);
	const show = page.getByRole('radiogroup', { name: 'Show' });
	await show.getByRole('radio', { name: /Dark/ }).click();
	await expect(cards).toHaveCount(2);
	await show.getByRole('radio', { name: /Mine/ }).click();
	await expect(cards).toHaveCount(0);
	await show.getByRole('radio', { name: /All/ }).click();
	await page.getByLabel('Search design systems').fill('paper');
	await expect(cards).toHaveCount(2);
	await page.getByLabel('Search design systems').fill('rounded');
	await expect(cards).toHaveCount(1);
	if (SHOTS && browserName === 'webkit') {
		await page.getByLabel('Search design systems').fill('');
		await page.screenshot({ path: `${SHOTS}/design-systems.png` });
		await page.getByLabel('Search design systems').fill('rounded');
	}

	await cards.first().click();
	await expect(page).toHaveURL(/\/design-systems\?id=paper$/);
	const spec = page.getByTestId('specimen');
	await expect(spec.locator('.tok[data-token="--color-accent"]')).toContainText('#1f9d55');
	await page.getByRole('tab', { name: 'DESIGN.md' }).click();
	await expect(page.getByTestId('ds-md').locator('h1')).toContainText('Paper');
	await page.getByRole('tab', { name: 'Tokens' }).click();
	await expect(page.getByTestId('ds-tokens')).toContainText('--color-accent: #1f9d55;');
	await page.getByRole('radio', { name: 'JSON' }).click();
	await expect(page.getByTestId('ds-tokens')).toContainText('"color-accent": "#1f9d55"');
	await page.getByRole('tab', { name: 'Files' }).click();
	await expect(page.getByText('tokens.css', { exact: true })).toBeVisible();
	// The seeded "Board deck" uses Paper.
	await page.getByRole('tab', { name: /Used by/ }).click();
	await expect(page.locator('a.list-row', { hasText: 'Board deck' })).toBeVisible();
});

test('import a design system, start a deck with it and move between slides', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/design-systems');
	await expect(page.locator('[data-ds]')).toHaveCount(5);

	await setFolder(page, harborFolder());
	await page.getByRole('button', { name: 'Import folder' }).click();
	const modal = page.getByRole('dialog', { name: 'Import a design system' });
	await modal.getByRole('button', { name: /Choose/ }).click();
	await expect(modal.getByTestId('ds-check')).toContainText('DESIGN.md');
	await expect(modal.getByLabel('Display name')).toHaveValue('Harbor');
	await modal.getByRole('button', { name: 'Import' }).click();
	await expect(modal).toBeHidden();

	// The detail page shows the imported tokens.
	await expect(page).toHaveURL(/\/design-systems\?id=harbor$/);
	await expect(page.getByTestId('specimen').locator('.tok[data-token="--color-accent"]')).toContainText('#ff8a3d');
	await page.getByRole('button', { name: 'Use for new design' }).click();

	await expect(page).toHaveURL(/\/\?ds=harbor$/);
	await expect(page.getByRole('button', { name: 'Design system' })).toContainText('Harbor');
	await page.getByLabel('Describe your design').fill('Quarterly update for the harbor ops team.');
	await page.getByRole('radio', { name: 'Slide deck' }).click();
	await page.getByLabel('Describe your design').press('ControlOrMeta+Enter');
	await expect(page).toHaveURL(/\/studio\/id\d+$/);
	expect((await calls(page, 'create_project'))[0].args.input).toMatchObject({ kind: 'deck', designSystemId: 'harbor' });
	await expect(page.locator('.ds-chip')).toContainText('Harbor');

	// The deck's slides, from the preview.
	const rail = page.getByRole('navigation', { name: 'Slide list' });
	await expect(rail.locator('.slide-item')).toHaveCount(4);
	await expect(rail.locator('.slide-item').nth(1)).toContainText("What we'll cover");
	const count = page.getByTestId('slide-count');
	await expect(count).toHaveText('1 / 4');
	// The preview uses Harbor's tokens.
	const frame = page.frameLocator('iframe[title="Design preview"]');
	await expect(frame.locator('main.deck')).toBeVisible();

	await page.getByRole('button', { name: 'Next slide' }).click();
	await expect(count).toHaveText('2 / 4');
	await expect(rail.locator('.slide-item').nth(1)).toHaveAttribute('aria-current', 'true');
	await rail.locator('.slide-item').nth(3).click();
	await expect(count).toHaveText('4 / 4');
	await expect(page.getByRole('button', { name: 'Next slide' })).toBeDisabled();
	await page.getByRole('button', { name: 'Previous slide' }).click();
	await expect(count).toHaveText('3 / 4');
	// Arrow keys move too, when nothing has focus.
	await page.locator('body').click({ position: { x: 5, y: 300 } });
	await page.keyboard.press('ArrowLeft');
	await expect(count).toHaveText('2 / 4');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/deck.png` });

	// The slide list can be hidden.
	await page.getByRole('button', { name: 'Slide list' }).click();
	await expect(rail).toHaveCount(0);
});

test('create a design system with the agent, then save the draft to the library', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/design-systems');
	await page.getByRole('button', { name: 'Create with agent' }).click();
	const modal = page.getByRole('dialog', { name: 'Create a design system' });
	await modal.getByLabel('Name').fill('Orchard');
	await modal.getByLabel('Brief').fill('Fresh greens, rounded corners, friendly type.');
	await modal.getByLabel('Base on an existing system').selectOption('paper');
	await modal.getByRole('button', { name: 'Create' }).click();

	await expect(page).toHaveURL(/\/studio\/id\d+$/);
	await expect(page.getByText('Design system draft')).toBeVisible();
	const [draft] = await calls(page, 'ds_draft');
	expect(draft.args.input).toMatchObject({ name: 'Orchard', baseId: 'paper' });
	// The draft starts from the specimen page and the base system's tokens.
	const files = await page.evaluate(() => {
		const f = (window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake;
		return Object.values(f.repos)[0].files;
	});
	expect(files['tokens.css']).toContain('--color-accent: #1f9d55;');
	expect(Object.keys(files)).toEqual(expect.arrayContaining(['index.html', 'DESIGN.md']));
	expect(Object.keys(files)).not.toContain('manifest.json');

	await page.getByRole('button', { name: 'Save to library' }).click();
	await expect(page.getByText(/Saved .* to your design systems/)).toBeVisible();
	await page.goto('/design-systems');
	await page.getByRole('radiogroup', { name: 'Show' }).getByRole('radio', { name: /Mine/ }).click();
	await expect(page.locator('[data-ds="orchard"]')).toBeVisible();
});
