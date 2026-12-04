import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M10 exit criterion: "Stagger the feature cards in on scroll" produces working
 * code in an exported HTML file, in WebKit (Safari) and Chromium (Chrome).
 *
 * The spec is the one the scripted Motion agent writes (mockllm `stagger_spec`);
 * preview-devserver applies it with the same Rust code as the agent's
 * write_motion tool and exports the page with the app's single-file exporter.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/coffee-site');
const DEVSERVER = 'http://127.0.0.1:4310';

const SPEC = {
	version: 1,
	scenes: [
		{
			id: 'beans-reveal',
			name: 'Scroll: .features',
			trigger: { type: 'scroll', target: '.features', threshold: 0.2 },
			tracks: [
				{
					id: 'bean-cards',
					selector: '.features',
					stagger: { children: '.card', step: 0.08 },
					duration: 0.5,
					easing: 'smooth',
					keyframes: [
						{ offset: 0, opacity: 0, y: 24 },
						{ offset: 1, opacity: 1, y: 0 }
					]
				}
			]
		}
	]
};

const post = async (path: string, body: unknown) => {
	const res = await fetch(`${DEVSERVER}${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
	expect(res.ok, `${path}: ${res.status}`).toBe(true);
	return res.json();
};

/** A copy of the coffee site with the stagger applied; returns its folder and project id. */
async function animatedSite() {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-motion-'));
	cpSync(FIXTURE, dir, { recursive: true });
	const { id } = (await post('/api/open', { path: dir })) as { id: string };
	const out = (await post('/api/motion', { projectId: id, spec: SPEC })) as { ok: boolean; result: string; also: string[] };
	expect(out.ok, out.result).toBe(true);
	expect(out.also).toEqual(['motion.css', 'motion.js', 'index.html']);
	return { dir, id };
}

async function exported(dir: string, id: string): Promise<string> {
	const { html, warnings } = (await post('/api/export-html', { projectId: id })) as { html: string; warnings: string[] };
	expect(warnings).toEqual([]);
	// One self-contained file: the motion code is inlined.
	expect(html).not.toMatch(/(href|src)="motion\.(css|js)"/);
	const file = join(dir, '..', `${id}-export.html`);
	writeFileSync(file, html);
	return pathToFileURL(file).href;
}

const cards = (page: Page) => page.locator('.features > .card');
const opacities = (page: Page) => cards(page).evaluateAll((els) => els.map((e) => getComputedStyle(e).opacity));
const delays = (page: Page) =>
	cards(page).evaluateAll((els) => els.map((e) => e.getAnimations().map((a) => Math.round(Number((a.effect as KeyframeEffect).getTiming().delay)))));
const names = (page: Page) => cards(page).evaluateAll((els) => els.map((e) => getComputedStyle(e).animationName));

test.use({ viewport: { width: 900, height: 420 } });

test('stagger the feature cards in on scroll: the exported page plays it', async ({ page }) => {
	const { dir, id } = await animatedSite();
	expect(readFileSync(join(dir, 'motion.json'), 'utf8')).toContain('"bean-cards"');
	await page.goto(await exported(dir, id));
	await expect(page.locator('h1.title')).toBeVisible();

	// Below the fold: waiting in the first keyframe, not animating yet.
	await expect.poll(() => opacities(page)).toEqual(['0', '0', '0']);
	expect(await names(page)).toEqual(['none', 'none', 'none']);

	await page.locator('.features').scrollIntoViewIfNeeded();
	// Each card starts 80 ms after the one before, then they all end up shown.
	await expect.poll(() => delays(page)).toEqual([[0], [80], [160]]);
	expect(await names(page)).toEqual(['km-bean-cards', 'km-bean-cards', 'km-bean-cards']);
	await expect.poll(() => opacities(page), { timeout: 5000 }).toEqual(['1', '1', '1']);
	await expect
		.poll(() => cards(page).evaluateAll((els) => els.map((e) => getComputedStyle(e).transform)))
		.toEqual(['matrix(1, 0, 0, 1, 0, 0)', 'matrix(1, 0, 0, 1, 0, 0)', 'matrix(1, 0, 0, 1, 0, 0)']);
});

test('with reduced motion the cards just fade in', async ({ page }) => {
	const { dir, id } = await animatedSite();
	await page.emulateMedia({ reducedMotion: 'reduce' });
	await page.goto(await exported(dir, id));
	await page.locator('.features').scrollIntoViewIfNeeded();
	await expect.poll(() => names(page)).toEqual(['km-bean-cards-rm', 'km-bean-cards-rm', 'km-bean-cards-rm']);
	const kf = await cards(page)
		.first()
		.evaluate((e) => (e.getAnimations()[0].effect as KeyframeEffect).getKeyframes().map((k) => Object.keys(k).filter((p) => !['offset', 'computedOffset', 'easing', 'composite'].includes(p))));
	expect(kf).toEqual([['opacity'], ['opacity']]);
	await expect.poll(() => opacities(page), { timeout: 5000 }).toEqual(['1', '1', '1']);
});

test('the Kiln preview runs the same motion code under its CSP', async ({ page }) => {
	const { id } = await animatedSite();
	const errors: string[] = [];
	page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
	page.on('pageerror', (e) => errors.push(e.message));
	await page.goto(`${DEVSERVER}/p/${id}/index.html`);
	await expect.poll(() => opacities(page)).toEqual(['0', '0', '0']);
	await page.locator('.features').scrollIntoViewIfNeeded();
	await expect.poll(() => opacities(page), { timeout: 5000 }).toEqual(['1', '1', '1']);
	expect(errors).toEqual([]);
});

test('motion files open read-only in the code view until "Edit anyway"', async ({ page }) => {
	const { dir, id } = await animatedSite();
	const files: Record<string, string> = {};
	for (const f of ['index.html', 'styles.css', 'motion.json', 'motion.css', 'motion.js']) files[f] = readFileSync(join(dir, f), 'utf8');
	await installFakeBackend(page, { onboarded: true, agentModel: true, linked: { id, name: 'Coffee', files } });
	await page.setViewportSize({ width: 1400, height: 900 });
	await page.goto(`/studio/${id}`);
	await page.getByRole('radio', { name: 'Code' }).click();
	await page.getByRole('tab', { name: 'motion.css' }).click();
	const banner = page.getByTestId('motion-banner');
	await expect(banner).toContainText('Generated from motion.json');
	const editor = page.locator('.cm-content');
	await expect(editor).toHaveAttribute('aria-readonly', 'true');
	await banner.getByRole('button', { name: 'Edit anyway' }).click();
	await expect(banner.getByRole('button', { name: 'Edit anyway' })).toHaveCount(0);
	await expect(editor).not.toHaveAttribute('aria-readonly', 'true');
	await page.getByRole('tab', { name: 'motion.json' }).click();
	await expect(banner).toContainText('The animation spec');
	await expect(editor).toHaveAttribute('aria-readonly', 'true');
	await page.getByRole('tab', { name: 'styles.css' }).click();
	await expect(banner).toHaveCount(0);
});
