import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * Comments for the agent (CM-1…CM-7) on a real preview: the spike site is
 * copied to a temp folder and registered with preview-devserver, which runs the
 * same Rust code as the app to anchor comments and find their elements again.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/spike-site');
const DEVSERVER = 'http://127.0.0.1:4310';
type Call = { cmd: string; args: Record<string, unknown> };
const calls = (page: Page, cmd: string): Promise<Call[]> =>
	page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);

async function openStudio(page: Page) {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-comments-'));
	cpSync(FIXTURE, dir, { recursive: true });
	const res = await fetch(`${DEVSERVER}/api/open`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path: dir }) });
	const { id } = (await res.json()) as { id: string };
	const files: Record<string, string> = {};
	for (const f of ['index.html', 'styles.css', 'about.html', 'probe.js']) files[f] = readFileSync(join(dir, f), 'utf8');
	await installFakeBackend(page, { onboarded: true, agentModel: true, linked: { id, name: 'Spike site', files } });
	await page.goto(`/studio/${id}`);
	await expect(frameOf(page).locator('h1.title')).toBeVisible();
	await expect(inspector(page)).toBeVisible();
	return { dir, read: (f: string) => readFileSync(join(dir, f), 'utf8') };
}

const inspector = (page: Page) => page.getByRole('complementary', { name: 'Inspector' });
const frameOf = (page: Page) => page.frameLocator('iframe[title="Design preview"]');
const newPop = (page: Page) => page.getByRole('dialog', { name: 'New comment' });
const pin = (page: Page, n: number) => page.getByRole('button', { name: `Comment ${n}`, exact: true });
const commentsTab = (page: Page) => inspector(page).getByRole('tab', { name: /Comments/ });
const items = (page: Page) => inspector(page).getByTestId('comment-item');

async function comment(page: Page, target: ReturnType<ReturnType<typeof frameOf>['locator']>, text: string, chat = false) {
	await target.click({ position: { x: 4, y: 4 } });
	await expect(newPop(page)).toBeVisible();
	await newPop(page).getByRole('textbox', { name: 'Comment' }).fill(text);
	await newPop(page).getByRole('button', { name: chat ? 'Save & add to chat' : 'Save', exact: true }).click();
	await expect(newPop(page)).toHaveCount(0);
}

test('comment mode: click an element, write a note, a numbered pin appears and stays after a reload', async ({ page }) => {
	await openStudio(page);
	await page.getByRole('button', { name: 'Comment', exact: true }).first().click();
	await expect(page.getByRole('status').filter({ hasText: 'Comment mode' })).toBeVisible();

	await frameOf(page).locator('h1.title').click();
	const pop = newPop(page);
	await expect(pop.locator('.ctx-chip')).toHaveText('h1.title');
	await expect(pop).toContainText('index.html:14');
	await pop.getByRole('textbox', { name: 'Comment' }).fill('Headline feels generic.');
	await pop.getByRole('button', { name: 'Save', exact: true }).click();
	await expect(pin(page, 1)).toBeVisible();
	await expect(inspector(page).getByTestId('open-comments')).toHaveText('1');

	await commentsTab(page).click();
	await expect(items(page)).toHaveCount(1);
	await expect(items(page).first()).toContainText('h1.title');
	await expect(items(page).first()).toContainText(':14');
	await expect(items(page).first()).toContainText('Headline feels generic.');

	// The pin opens the comment.
	await pin(page, 1).click();
	const open = page.getByRole('dialog', { name: 'Comment 1' });
	await expect(open).toContainText('Headline feels generic.');
	await page.keyboard.press('Escape');
	await expect(open).toHaveCount(0);

	// Kept with the project (CM-7).
	await page.reload();
	await expect(pin(page, 1)).toBeVisible();
	await commentsTab(page).click();
	await expect(items(page)).toHaveCount(1);
});

test('a comment on selected text keeps the quote', async ({ page }) => {
	await openStudio(page);
	await page.keyboard.press('c');
	await expect(page.getByRole('status').filter({ hasText: 'Comment mode' })).toBeVisible();
	// Select "Find it" and click it, as a drag selection ends.
	await frameOf(page)
		.locator('p.lead em')
		.evaluate((el) => {
			const r = document.createRange();
			r.selectNodeContents(el);
			getSelection()!.removeAllRanges();
			getSelection()!.addRange(r);
			(el as HTMLElement).click();
		});
	await expect(newPop(page)).toContainText('“Find it”');
	await expect(newPop(page).locator('.ctx-chip')).toHaveText('em');
	await newPop(page).getByRole('textbox', { name: 'Comment' }).fill('Make this bolder.');
	await newPop(page).getByRole('button', { name: 'Save', exact: true }).click();
	await commentsTab(page).click();
	await expect(items(page).first()).toContainText('“Find it”');
});

test('three comments go to the agent: resolved or flagged for review, and the pins update', async ({ page }) => {
	await openStudio(page);
	await page.keyboard.press('c');
	await comment(page, frameOf(page).locator('h1.title'), 'Headline feels generic.');
	await comment(page, frameOf(page).locator('p.lead'), 'Warmer colour.');
	await comment(page, frameOf(page).locator('a.logo'), 'Use our photo here [cannot]');
	for (const n of [1, 2, 3]) await expect(pin(page, n)).toBeVisible();

	await commentsTab(page).click();
	await expect(inspector(page).getByTestId('comment-count')).toHaveText('3 open');
	await inspector(page).getByRole('button', { name: 'Send to agent' }).click();

	await expect(page.locator('.msg-user').last()).toContainText('3 comments · #1, #2, #3');
	const ai = page.locator('.msg-ai').last();
	await expect(ai.locator('.who .role-chip')).toHaveText('Editor');
	const results = ai.getByTestId('comment-results');
	await expect(results.locator('.cres.resolved')).toHaveCount(2);
	await expect(results.locator('.cres.review')).toContainText("Needs review: That needs a photo the project doesn't have.");

	// Resolved pins go; the one that needs review stays (and counts as open).
	await expect(pin(page, 1)).toHaveCount(0);
	await expect(pin(page, 2)).toHaveCount(0);
	await expect(pin(page, 3)).toBeVisible();
	await expect(items(page)).toHaveCount(1);
	await expect(items(page).first()).toContainText('Needs review');
	await inspector(page).getByRole('radio', { name: 'Resolved' }).click();
	await expect(items(page)).toHaveCount(2);

	// CM-4: each comment went with its element's computed styles.
	const [send] = await calls(page, 'agent_send');
	const sent = (send.args.request as { comments: { id: string; styles: [string, string][] }[] }).comments;
	expect(sent).toHaveLength(3);
	expect(sent[0].styles.find(([k]) => k === 'font-size')?.[1]).toBe('56px');
});

test('a comment follows its element through edits, and is orphaned when the element is deleted', async ({ page }) => {
	const site = await openStudio(page);
	await page.keyboard.press('c');
	const cards = frameOf(page).locator('article.card');
	await comment(page, cards.nth(1), 'Calmer icon.');
	await commentsTab(page).click();
	await expect(items(page).first()).toContainText(':21');

	// Duplicate the first card: the commented card moves down a line, its pin follows.
	await page.keyboard.press('v');
	await cards.nth(0).click({ position: { x: 4, y: 4 } });
	await inspector(page).getByRole('tab', { name: 'Inspect' }).click();
	await inspector(page).getByRole('button', { name: 'Duplicate' }).click();
	await expect(cards).toHaveCount(4);
	await commentsTab(page).click();
	await expect(items(page).first()).toContainText(':22');
	await expect(pin(page, 1)).toBeVisible();

	// Delete the commented card.
	await cards.filter({ hasText: 'Calm search' }).click({ position: { x: 4, y: 4 } });
	await inspector(page).getByRole('tab', { name: 'Inspect' }).click();
	await inspector(page).getByRole('button', { name: 'Delete' }).click();
	await expect(cards).toHaveCount(3);
	expect(site.read('index.html')).not.toContain('Calm search');
	await expect(pin(page, 1)).toHaveCount(0);
	await commentsTab(page).click();
	await expect(items(page)).toHaveCount(0);
	await inspector(page).getByRole('radio', { name: 'Resolved' }).click();
	await expect(items(page).first()).toContainText('Element removed');
});

test('save & add to chat attaches the comment to the next message', async ({ page }) => {
	await openStudio(page);
	await page.keyboard.press('c');
	await comment(page, frameOf(page).locator('p.lead'), 'Shorter, please.', true);
	await expect(page.getByTestId('comment-chip')).toHaveText(/1 comment · #1/);
	const box = page.getByLabel('Message the agent');
	await box.fill('Also keep it friendly');
	await box.press('Enter');
	await expect(page.locator('.msg-ai').last().getByTestId('comment-results').locator('.cres.resolved')).toHaveCount(1);
	await expect(page.getByTestId('comment-chip')).toHaveCount(0);
	const [send] = await calls(page, 'agent_send');
	const req = send.args.request as { prompt: string; comments: { id: string }[] };
	expect(req.prompt).toBe('Also keep it friendly');
	expect(req.comments).toHaveLength(1);
});
