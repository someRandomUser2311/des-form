import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;
const tip = (page: Page) => page.getByRole('tooltip');
const card = (page: Page) => page.locator('.tour-card');
const next = (page: Page) => card(page).getByRole('button', { name: /^(Next|Done)$/ });

async function overlap(page: Page) {
	const [r, c] = [await page.locator('.tour-ring').boundingBox(), await card(page).boundingBox()];
	if (!r || !c) return -1;
	return Math.max(0, Math.min(r.x + r.width, c.x + c.width) - Math.max(r.x, c.x)) * Math.max(0, Math.min(r.y + r.height, c.y + c.height) - Math.max(r.y, c.y));
}

test('tooltips: hover, shortcuts, disabled controls, keyboard and the off switch', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true });
	await page.goto('/projects');
	await expect(page.locator('.pcard').first()).toBeVisible();

	// Hover shows the tip after a short delay, next to the control.
	const grid = page.getByRole('radio', { name: 'Grid' });
	await grid.hover();
	await expect(tip(page)).toHaveText('Show as cards');
	const [g, t] = [await grid.boundingBox(), await tip(page).boundingBox()];
	expect(t!.y).toBeGreaterThan(g!.y + g!.height - 1);
	await expect(grid).toHaveAttribute('aria-describedby', 'kiln-tip');

	// Moving off hides it; pressing hides it.
	await page.mouse.move(5, 500);
	await expect(tip(page)).toHaveCount(0);
	await expect(grid).not.toHaveAttribute('aria-describedby', 'kiln-tip');
	await page.getByRole('radio', { name: 'List' }).hover();
	await expect(tip(page)).toHaveText('Show as a table');
	await grid.hover();
	await expect(tip(page)).toHaveText('Show as cards');
	await page.mouse.down();
	await expect(tip(page)).toHaveCount(0);
	await page.mouse.up();

	// Studio: a shortcut is shown apart, disabled buttons get tips too, and
	// near the bottom edge the tip flips above.
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await expect(page.locator('.chat-head')).toContainText('fake-agent');
	await page.getByRole('button', { name: 'Interact' }).hover();
	await expect(tip(page)).toContainText('Interact: use the page like a visitor');
	await expect(tip(page).locator('.tip-kbd')).toHaveText('H');
	const [b, d] = [await page.getByRole('button', { name: 'Interact' }).boundingBox(), await tip(page).boundingBox()];
	expect(d!.y + d!.height).toBeLessThanOrEqual(b!.y + 1);
	await page.getByRole('button', { name: 'Comment', exact: true }).hover();
	await expect(tip(page)).toContainText('leave a note for the agent');
	await page.getByRole('button', { name: 'Who handles this message' }).hover();
	await expect(tip(page)).toContainText('Auto →');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/tooltip.png` });

	// Keyboard focus shows it at once; Escape hides it.
	// (WebKit doesn't Tab to buttons, so focus one right after a key press.)
	await page.mouse.move(5, 5);
	await expect(tip(page)).toHaveCount(0);
	await page.getByLabel('Message the agent').focus();
	await page.keyboard.press('Shift');
	await page.getByRole('button', { name: 'Attach images' }).focus();
	await expect(tip(page)).toContainText('Attach screenshots');
	await page.keyboard.press('Escape');
	await expect(tip(page)).toHaveCount(0);

	// Settings → Appearance turns them off.
	await page.goto('/settings#appearance');
	await page.locator('label.switch:has(input[aria-label="Show tooltips"])').click();
	await page.getByRole('button', { name: 'Dark' }).hover();
	await page.waitForTimeout(800);
	await expect(tip(page)).toHaveCount(0);
	await page.reload();
	await page.getByRole('button', { name: 'Dark' }).hover();
	await page.waitForTimeout(800);
	await expect(tip(page)).toHaveCount(0);
	await page.locator('label.switch:has(input[aria-label="Show tooltips"])').click();
	await page.getByRole('button', { name: 'Dark' }).hover();
	await expect(tip(page)).toHaveText('Always dark');
});

test('tour: the Kiln tour plays once on Home, then from Help', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true, tours: true });
	await page.goto('/');

	await expect(card(page)).toContainText('Welcome to Kiln');
	await expect(card(page)).toContainText('1 of 12');
	await expect(page.locator('.tour-ring')).toHaveCount(0);
	await next(page).click();
	await expect(card(page)).toContainText('Start with a brief');
	await expect(page.locator('.tour-ring')).toBeVisible();
	// The ring surrounds the brief box.
	const [ring, brief] = [await page.locator('.tour-ring').boundingBox(), await page.locator('[data-tour="home.brief"]').boundingBox()];
	expect(ring!.x).toBeLessThanOrEqual(brief!.x);
	expect(ring!.x + ring!.width).toBeGreaterThanOrEqual(brief!.x + brief!.width);
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/tour-home.png` });

	// Keys move through it; the card stays on screen beside sidebar targets.
	for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowRight');
	await expect(card(page)).toContainText('Projects');
	await expect(card(page)).toBeInViewport({ ratio: 1 });
	await page.keyboard.press('ArrowLeft');
	await expect(card(page)).toContainText('Not sure where to start?');
	for (let i = 0; i < 7; i++) await page.keyboard.press('ArrowRight');
	await expect(card(page)).toContainText('Help is always here');
	await expect(card(page)).toContainText('12 of 12');
	await next(page).click();
	await expect(card(page)).toHaveCount(0);

	// Seen: not again on the next visit.
	await page.reload();
	await expect(page.getByLabel('Describe your design')).toBeVisible();
	await page.waitForTimeout(900);
	await expect(card(page)).toHaveCount(0);

	// Help → Take the Kiln tour replays it; Esc leaves.
	await page.goto('/projects');
	await page.getByRole('button', { name: 'Help' }).click();
	await page.getByRole('menuitem', { name: 'Take the Kiln tour' }).click();
	await expect(page).toHaveURL(/\/$/);
	await expect(card(page)).toContainText('Welcome to Kiln');
	await page.keyboard.press('Escape');
	await expect(card(page)).toHaveCount(0);
});

test('tour: the Studio tour on the first visit, every step on target', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true, agentModel: true, tours: true });
	// The Kiln tour was already seen.
	await page.addInitScript(() => localStorage.getItem('kiln.tours.v1') ?? localStorage.setItem('kiln.tours.v1', JSON.stringify({ seen: ['app'] })));
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();

	await expect(card(page)).toContainText('The Studio');
	await expect(card(page)).toContainText('1 of 14');
	const titles = ['The chat', 'Describe a change', 'Who handles it', 'Context meter', 'Usage for this chat', 'Live preview', 'Tools and zoom', 'Inspector and Layers', 'Device widths', 'Preview, Split, Code', 'Undo and redo', 'Export', 'Replay any time'];
	for (const title of titles) {
		await next(page).click();
		await expect(card(page).locator('h3')).toHaveText(title);
		await expect(page.locator('.tour-ring')).toBeVisible();
		await expect(card(page)).toBeInViewport({ ratio: 1 });
		// The card doesn't cover what it points at (once it has moved there).
		if (title !== 'Live preview' && title !== 'The chat') await expect.poll(() => overlap(page), { message: title }).toBe(0);
		if (SHOTS && browserName === 'webkit' && title === 'Who handles it') await page.screenshot({ path: `${SHOTS}/tour-studio.png` });
	}
	await next(page).click();
	await expect(card(page)).toHaveCount(0);

	// The ? button in the Studio replays it; leaving the Studio ends it.
	await page.getByRole('button', { name: 'Studio tour' }).click();
	await expect(card(page)).toContainText('The Studio');
	await next(page).click();
	await page.evaluate(() => history.back());
	await expect(card(page)).toHaveCount(0);
});
