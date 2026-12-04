import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * The Studio's Inspector, Layers and code ↔ element links on a real preview:
 * the spike site is registered with preview-devserver (the same Rust code the
 * app runs), and the fake backend shows it as a project.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/spike-site');
const DEVSERVER = 'http://127.0.0.1:4310';

/** The page's own script adds a toast at the top of <main>, so it has no source line. */
const TOAST_JS = `const t = document.createElement('div');
t.className = 'toast';
t.style.padding = '10px';
t.innerHTML = '<span>Saved just now</span>';
document.querySelector('main').prepend(t);
`;

async function openStudio(page: Page) {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-inspect-'));
	cpSync(FIXTURE, dir, { recursive: true });
	const index = readFileSync(join(dir, 'index.html'), 'utf8').replace(
		'<script type="module" src="probe.js"></script>',
		// Same line, so the source lines stay as in the fixture.
		'<script type="module" src="probe.js"></script><script src="toast.js" defer></script>'
	);
	writeFileSync(join(dir, 'index.html'), index);
	writeFileSync(join(dir, 'toast.js'), TOAST_JS);

	const res = await fetch(`${DEVSERVER}/api/open`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path: dir }) });
	const { id } = (await res.json()) as { id: string };
	const files: Record<string, string> = {};
	for (const f of ['index.html', 'styles.css', 'about.html', 'toast.js', 'probe.js']) files[f] = readFileSync(join(dir, f), 'utf8');

	await installFakeBackend(page, { onboarded: true, linked: { id, name: 'Spike site', files } });
	await page.goto(`/studio/${id}`);
	const frame = page.frameLocator('iframe[title="Design preview"]');
	await expect(frame.locator('div.toast')).toBeVisible();
	// The element map has arrived once the Layers tree can list the page.
	await expect(page.getByRole('complementary', { name: 'Inspector' })).toBeVisible();
	return frame;
}

const inspector = (page: Page) => page.getByRole('complementary', { name: 'Inspector' });
const title = (page: Page) => inspector(page).locator('b.title');
const crumbs = (page: Page) => inspector(page).getByRole('navigation', { name: 'Element path' });

test('clicking an element fills the Inspector and the composer', async ({ page }) => {
	const frame = await openStudio(page);
	await expect(inspector(page).getByText('Select an element')).toBeVisible();

	await frame.locator('h1.title').hover();
	await expect(page.locator('.overlay .hov .tag')).toHaveText(/^h1\.title \d+×\d+ · index\.html:14$/);
	// Drawn, not just in the DOM (the global modal .overlay class once hid it).
	await expect(page.locator('.overlay .hov')).toBeVisible();
	await frame.locator('h1.title').click();

	await expect(title(page)).toHaveText('h1.title');
	await expect(crumbs(page).getByRole('button')).toHaveText(['body', 'header.site-header', 'h1.title']);
	await expect(inspector(page).locator('.src-link')).toContainText('index.html:14');
	await expect(inspector(page).getByTestId('element-html')).toHaveText('<h1 class="title">Notes that stay out of your way</h1>');
	await expect(inspector(page).getByText('Typography')).toBeVisible();
	// Source elements get the editable style panel (M8).
	await expect(inspector(page).getByTestId('style-panel').getByRole('textbox', { name: 'Size', exact: true })).toHaveValue('56px');
	await expect(page.locator('.composer .ctx-chip')).toHaveText(['h1.title']);
});

test('keys move to the parent, children and siblings; Esc clears', async ({ page }) => {
	const frame = await openStudio(page);
	await frame.locator('h1.title').click();
	await expect(title(page)).toHaveText('h1.title');

	// Focus is in the preview: the bridge forwards the keys.
	await page.keyboard.press('Shift+Enter');
	await expect(title(page)).toHaveText('header.site-header');
	await page.keyboard.press('Enter');
	await expect(title(page)).toHaveText('a.logo');
	await page.keyboard.press('Tab');
	await expect(title(page)).toHaveText('nav');
	await page.keyboard.press('Shift+Tab');
	await expect(title(page)).toHaveText('a.logo');

	// The Inspector's own buttons do the same.
	await inspector(page).getByRole('button', { name: 'Select the next sibling' }).click();
	await expect(title(page)).toHaveText('nav');
	await crumbs(page).getByRole('button', { name: 'body' }).click();
	await expect(title(page)).toHaveText('body');

	await frame.locator('p.lead').click({ position: { x: 4, y: 4 } });
	await expect(title(page)).toHaveText('p.lead');
	await page.keyboard.press('Escape');
	await expect(inspector(page).getByText('Select an element')).toBeVisible();
	await expect(page.locator('.overlay .sel')).toHaveCount(0);
});

test('shift-click selects several elements', async ({ page }) => {
	const frame = await openStudio(page);
	await frame.locator('h1.title').click();
	await frame.locator('section.cards article').nth(1).click({ modifiers: ['Shift'], position: { x: 4, y: 4 } });
	await expect(inspector(page).getByText('2 elements')).toBeVisible();
	await expect(page.locator('.overlay .sel')).toHaveCount(2);
	await expect(page.locator('.composer .ctx-chip')).toHaveText(['h1.title', 'article.card']);

	// Shift-click again takes it back out.
	await frame.locator('h1.title').click({ modifiers: ['Shift'] });
	await expect(title(page)).toHaveText('article.card');
	await expect(page.locator('.composer .ctx-chip')).toHaveCount(1);
});

test('Layers lists the page and selects from the tree', async ({ page }) => {
	await openStudio(page);
	await inspector(page).getByRole('tab', { name: 'Layers' }).click();
	const row = (name: string) => inspector(page).getByRole('treeitem').filter({ hasText: name });
	await expect(row('section.cards')).toBeVisible();

	await row('section.cards').hover();
	await expect(page.locator('.overlay .hov .tag')).toHaveText(/^section\.cards \d+×\d+ · index\.html:19$/);
	await row('section.cards').click();
	await expect(row('section.cards')).toHaveAttribute('aria-selected', 'true');
	await expect(page.locator('.overlay .sel .tag')).toHaveText(/^section\.cards/);

	// Expanding shows its children; shift-click adds one.
	await row('section.cards').getByRole('button', { name: 'Expand' }).click();
	await row('article.card').first().click({ modifiers: ['Shift'] });
	await expect(page.locator('.overlay .sel')).toHaveCount(2);

	// The toggle hides the panel; I brings it back.
	await page.getByRole('button', { name: 'Hide the Inspector' }).click();
	await expect(inspector(page)).toHaveCount(0);
	await page.locator('body').press('i');
	await expect(inspector(page)).toBeVisible();
});

test('the selection marks its code lines, and a code line selects its element', async ({ page }) => {
	const frame = await openStudio(page);
	await frame.locator('section.cards article').first().click({ position: { x: 4, y: 4 } });
	await expect(title(page)).toHaveText('article.card');
	await page.keyboard.press('Shift+Enter');
	await expect(title(page)).toHaveText('section.cards');
	await inspector(page).locator('.src-link').click();

	const code = page.locator('.cm-content');
	await expect(code).toBeVisible();
	// Lines 19–23 of index.html are marked.
	await expect(page.locator('.cm-line.cm-kiln-sel')).toHaveCount(5);
	await expect(page.locator('.cm-line.cm-kiln-sel').first()).toContainText('<section class="cards">');

	await page.locator('.cm-line').filter({ hasText: 'class="logo"' }).click();
	await expect(title(page)).toHaveText('a.logo');
	await expect(page.locator('.cm-line.cm-kiln-sel')).toHaveCount(1);
	await expect(page.locator('.overlay .sel .tag')).toHaveText(/^a\.logo/);
});

test('an element the script created is selected by selector and snapshot', async ({ page }) => {
	const frame = await openStudio(page);
	await frame.locator('div.toast').hover({ position: { x: 2, y: 2 } });
	await expect(page.locator('.overlay .hov .tag')).toHaveText(/^div\.toast \d+×\d+ · runtime$/);
	await frame.locator('div.toast').click({ position: { x: 2, y: 2 } });

	await expect(title(page)).toHaveText('div.toast');
	await expect(crumbs(page).getByRole('button')).toHaveText(['body', 'main', 'div.toast']);
	await expect(inspector(page).getByText('Created at runtime')).toBeVisible();
	await expect(inspector(page).locator('code.selector')).toHaveText(/div\.toast/);
	await expect(inspector(page).getByTestId('element-html')).toHaveText('<div class="toast" style="padding: 10px;"><span>Saved just now</span></div>');
	await expect(page.locator('.overlay .sel.rt')).toHaveCount(1);
	await expect(page.locator('.composer .ctx-chip.rt')).toContainText('runtime');

	// Its parent has source again.
	await page.keyboard.press('Shift+Enter');
	await expect(title(page)).toHaveText('main');
	await expect(inspector(page).locator('.src-link')).toContainText('index.html:16');
});
