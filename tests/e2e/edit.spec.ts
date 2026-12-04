import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * Manual edits (ME-1…ME-6) on a real preview: the spike site is copied to a
 * temp folder and registered with preview-devserver, which runs the same Rust
 * edit code as the app. Every test checks the bytes that changed on disk.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/spike-site');
const DEVSERVER = 'http://127.0.0.1:4310';
const TOKENS = `:root {
  --space-4: 16px;
  --space-5: 24px;
  --color-accent: #3d5afe;
  --radius-md: 14px;
}
`;

interface Site {
	dir: string;
	read: (f: string) => string;
	orig: Record<string, string>;
}

async function openStudio(page: Page): Promise<Site> {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-edit-'));
	cpSync(FIXTURE, dir, { recursive: true });
	const index = readFileSync(join(dir, 'index.html'), 'utf8').replace(
		'<link rel="stylesheet" href="styles.css">',
		// Same line, so the source lines stay as in the fixture.
		'<link rel="stylesheet" href="tokens.css"><link rel="stylesheet" href="styles.css">'
	);
	writeFileSync(join(dir, 'index.html'), index);
	writeFileSync(join(dir, 'tokens.css'), TOKENS);

	const res = await fetch(`${DEVSERVER}/api/open`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path: dir }) });
	const { id } = (await res.json()) as { id: string };
	const read = (f: string) => readFileSync(join(dir, f), 'utf8');
	const orig: Record<string, string> = {};
	for (const f of ['index.html', 'styles.css', 'tokens.css', 'about.html', 'probe.js']) orig[f] = read(f);

	await installFakeBackend(page, { onboarded: true, linked: { id, name: 'Spike site', files: { ...orig } } });
	await page.goto(`/studio/${id}`);
	await expect(page.frameLocator('iframe[title="Design preview"]').locator('h1.title')).toBeVisible();
	await expect(inspector(page)).toBeVisible();
	return { dir, read, orig };
}

const inspector = (page: Page) => page.getByRole('complementary', { name: 'Inspector' });
const frameOf = (page: Page) => page.frameLocator('iframe[title="Design preview"]');
const panel = (page: Page) => inspector(page).getByTestId('style-panel');
const field = (page: Page, name: string) => panel(page).getByRole('textbox', { name, exact: true });

async function select(page: Page, target: ReturnType<ReturnType<typeof frameOf>['locator']>, title: string) {
	await target.click({ position: { x: 4, y: 4 } });
	await expect(inspector(page).locator('b.title')).toHaveText(title);
	await expect(panel(page)).toBeVisible();
}

const style = (page: Page, sel: string, prop: string, nth = 0) =>
	frameOf(page)
		.locator(sel)
		.nth(nth)
		.evaluate((el, p) => getComputedStyle(el).getPropertyValue(p), prop, { timeout: 2000 })
		// The page may be reloading after the edit: poll again.
		.catch(() => '');

test('a style change shows live, then goes to the class rule only this element uses', async ({ page }) => {
	const site = await openStudio(page);
	await select(page, frameOf(page).locator('p.lead'), 'p.lead');

	const size = field(page, 'Size');
	await size.click();
	await size.fill('24');
	// Live, before anything is written.
	await expect.poll(() => style(page, 'p.lead', 'font-size')).toBe('24px');
	expect(site.read('styles.css')).toBe(site.orig['styles.css']);

	await size.press('Enter');
	await expect.poll(() => site.read('styles.css')).toBe(site.orig['styles.css'].replace('.lead { font-size: 20px;', '.lead { font-size: 24px;'));
	expect(site.read('index.html')).toBe(site.orig['index.html']);
	await expect.poll(() => style(page, 'p.lead', 'font-size')).toBe('24px');
	await expect(inspector(page).getByTestId('edits-foot')).toContainText('1 manual edit');
});

test('a rule shared by several elements asks: only this one, or all of them (snapped to a token)', async ({ page }) => {
	const site = await openStudio(page);
	const cards = frameOf(page).locator('article.card');

	// Only this one → the style attribute.
	await select(page, cards.nth(0), 'article.card');
	const radius = field(page, 'Radius');
	await radius.click();
	await radius.fill('10');
	await radius.press('Enter');
	const ask = panel(page).getByRole('alertdialog', { name: 'Where to write the change' });
	await expect(ask).toContainText('.card is used by 3 elements');
	await ask.getByRole('button', { name: 'Only this one' }).click();
	await expect
		.poll(() => site.read('index.html'))
		.toBe(site.orig['index.html'].replace('<article class="card"><h2>Fast', '<article class="card" style="border-radius: 10px"><h2>Fast'));
	expect(site.read('styles.css')).toBe(site.orig['styles.css']);
	await expect.poll(() => style(page, 'article.card', 'border-top-left-radius', 0)).toBe('10px');
	await expect.poll(() => style(page, 'article.card', 'border-top-left-radius', 1)).toBe('14px');

	// All 3 → the .card rule; 15 snaps to --space-4.
	await select(page, cards.nth(1), 'article.card');
	const pad = field(page, 'Padding top');
	await pad.click();
	await pad.fill('15');
	await pad.press('Enter');
	await ask.getByRole('button', { name: 'All 3' }).click();
	await expect.poll(() => site.read('styles.css')).toBe(site.orig['styles.css'].replace('padding: 20px; }', 'padding: 20px; padding-top: var(--space-4); }'));
	for (const n of [0, 1, 2]) await expect.poll(() => style(page, 'article.card', 'padding-top', n)).toBe('16px');
	await expect(field(page, 'Padding top')).toHaveValue('var(--space-4)');
	await expect(inspector(page).getByTestId('edits-foot')).toContainText('2 manual edits');
});

test('a colour token swatch writes the token to the rule', async ({ page }) => {
	const site = await openStudio(page);
	await select(page, frameOf(page).locator('h1.title'), 'h1.title');
	await panel(page).getByRole('button', { name: 'Text color color-accent' }).click();
	await expect
		.poll(() => site.read('styles.css'))
		.toBe(site.orig['styles.css'].replace('max-width: 14ch; }', 'max-width: 14ch; color: var(--color-accent); }'));
	await expect.poll(() => style(page, 'h1.title', 'color')).toBe('rgb(61, 90, 254)');
	await expect(panel(page).locator('[data-prop="color"] .token-tag')).toHaveText('color-accent');
});

test('a link is replaced: only its href changes', async ({ page }) => {
	const site = await openStudio(page);
	await select(page, frameOf(page).locator('a.logo'), 'a.logo');
	const href = panel(page).getByRole('combobox', { name: 'Link address' }).or(panel(page).getByRole('textbox', { name: 'Link address' }));
	await expect(href).toHaveValue('index.html');
	await href.fill('about.html');
	await href.press('Enter');
	await expect
		.poll(() => site.read('index.html'))
		.toBe(site.orig['index.html'].replace('<a class="logo" href="index.html">', '<a class="logo" href="about.html">'));
	await expect(frameOf(page).locator('a.logo')).toHaveAttribute('href', 'about.html');
});

test('duplicate, delete and move change exactly the element’s lines', async ({ page }) => {
	const site = await openStudio(page);
	const cards = frameOf(page).locator('article.card');
	const orig = site.orig['index.html'];
	const line = (s: string) => orig.split('\n').find((l) => l.includes(s))!;
	const [fast, yours] = [line('Fast capture'), line('Yours')];

	await select(page, cards.nth(2), 'article.card');
	await inspector(page).getByRole('button', { name: 'Duplicate' }).click();
	await expect.poll(() => site.read('index.html')).toBe(orig.replace(yours, `${yours}\n${yours}`));
	await expect(cards).toHaveCount(4);
	// The copy is selected; Delete takes it back out.
	await expect(page.locator('.overlay .sel')).toHaveCount(1);
	await inspector(page).getByRole('button', { name: 'Delete' }).click();
	await expect.poll(() => site.read('index.html')).toBe(orig);
	await expect(cards).toHaveCount(3);

	await select(page, cards.nth(0), 'article.card');
	await inspector(page).getByRole('button', { name: 'Move down' }).click();
	const calm = line('Calm search');
	await expect.poll(() => site.read('index.html')).toBe(orig.replace(`${fast}\n${calm}`, `${calm}\n${fast}`));
	await expect(cards.nth(1)).toContainText('Fast capture');
	// Still selected after the reload: move it back with the keyboard.
	await expect(inspector(page).locator('b.title')).toHaveText('article.card');
	await page.keyboard.press('Alt+ArrowUp');
	await expect.poll(() => site.read('index.html')).toBe(orig);
	await expect(cards.nth(0)).toContainText('Fast capture');
	await expect(inspector(page).getByTestId('edits-foot')).toContainText('4 manual edits');
	expect(site.read('styles.css')).toBe(site.orig['styles.css']);
});
