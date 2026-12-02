import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const FIXTURE = join(import.meta.dirname, '../fixtures/spike-site');

/** Copy the spike site to a temp folder so edits never touch the fixture. */
function freshSite() {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-e2e-'));
	cpSync(FIXTURE, dir, { recursive: true });
	return dir;
}

async function openSite(page: Page, dir: string) {
	await page.goto(`/dev/preview?folder=${encodeURIComponent(dir)}`);
	await expect(page.locator('.log li', { hasText: 'Bridge connected · index.html' }).first()).toBeVisible();
	return page.frameLocator('iframe[title="Design preview"]');
}

test('spike probes pass inside the sandboxed preview', async ({ page }) => {
	const frame = await openSite(page, freshSite());
	const results = frame.locator('#probe-results');
	await expect(results).not.toHaveText('running…');
	const text = await results.textContent();
	expect(text).toContain('PASS  es-module-import');
	expect(text).toContain('PASS  local-font');
	expect(text).toContain('PASS  parent-document-blocked');
	expect(text).toContain('PASS  remote-script-blocked');
	expect(text).not.toContain('FAIL');
});

test('hover shows tag, size and source line', async ({ page }) => {
	const frame = await openSite(page, freshSite());
	await frame.locator('h1.title').hover();
	await expect(page.locator('.overlay .hov .tag')).toHaveText(/^h1\.title \d+×\d+ · index\.html:14$/);
});

test('double-click edits text and changes only that byte range', async ({ page }) => {
	const dir = freshSite();
	const before = readFileSync(join(dir, 'index.html'), 'utf8');
	const frame = await openSite(page, dir);
	await frame.locator('h1.title').dblclick();
	// The bridge selects the element's text when editing starts, so typing replaces it.
	await expect(frame.locator('h1.title[contenteditable]')).toBeFocused();
	await page.keyboard.type('Notes & ideas <fast>');
	await page.keyboard.press('Enter');
	await expect(page.locator('.log li', { hasText: 'Saved text of' })).toBeVisible();
	const after = readFileSync(join(dir, 'index.html'), 'utf8');
	expect(after).toBe(
		before.replace('Notes that stay out of your way', 'Notes &amp; ideas &lt;fast&gt;')
	);
});

test('text inside mixed content is not editable inline', async ({ page }) => {
	const dir = freshSite();
	const before = readFileSync(join(dir, 'index.html'), 'utf8');
	const frame = await openSite(page, dir);
	await frame.locator('p.lead').dblclick({ position: { x: 5, y: 5 } });
	await expect(page.locator('.log li.warn', { hasText: "can't be edited inline" })).toBeVisible();
	expect(readFileSync(join(dir, 'index.html'), 'utf8')).toBe(before);
});

test('select mode swallows clicks and selects the element', async ({ page }) => {
	let dialog = false;
	page.on('dialog', (d) => {
		dialog = true;
		void d.dismiss();
	});
	const frame = await openSite(page, freshSite());
	await frame.locator('button.cta').click();
	await expect(page.locator('.overlay .sel .tag')).toHaveText(/^button\.cta \d+×\d+ · index\.html:\d+$/);
	expect(dialog).toBe(false);
});

test('reload keeps the scroll position', async ({ page }) => {
	const frame = await openSite(page, freshSite());
	await frame.locator('h3.probe-title').scrollIntoViewIfNeeded();
	const y = await frame.locator('body').evaluate(() => scrollY);
	expect(y).toBeGreaterThan(300);
	await page.waitForTimeout(150); // let the throttled scroll report land
	await page.getByRole('button', { name: 'Reload' }).click();
	await expect(page.locator('.log li', { hasText: 'Bridge connected · index.html' })).toHaveCount(2);
	await expect.poll(() => frame.locator('body').evaluate(() => scrollY)).toBeGreaterThan(y - 5);
});
