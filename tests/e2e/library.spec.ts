import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M13 library: skills, templates and craft guides. The library commands run the
 * real Rust code in preview-devserver, on a library folder per test.
 */

const SHOTS = process.env.KILN_SHOTS;

type Call = { cmd: string; args: Record<string, unknown> };
const calls = (page: Page, cmd: string): Promise<Call[]> =>
	page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);
const toggle = (page: Page, name: string) => page.locator(`label.switch:has(input[aria-label="Include ${name}"])`).click();
const setFolder = (page: Page, path: string) =>
	page.evaluate((p) => ((window as unknown as { __fake: { nextFolder: string } }).__fake.nextFolder = p), path);

test('browse, search and preview skills; Use one on Home', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/library');
	const skills = page.locator('article[data-skill]');
	await expect(skills.first()).toBeVisible();
	const n = Number(await page.getByTestId('n-skills').textContent());
	expect(n).toBeGreaterThanOrEqual(10);
	await expect(skills).toHaveCount(n);
	// The design-system author is the agent's own: hidden from the library.
	await expect(page.locator('article[data-skill="design-system-author"]')).toHaveCount(0);

	await page.getByRole('radiogroup', { name: 'Category' }).getByRole('radio', { name: /Slides/ }).click();
	await expect(skills).toHaveCount(2);
	await page.getByLabel('Search skills and templates').fill('investor');
	await expect(skills).toHaveCount(1);
	await expect(skills.first()).toHaveAttribute('data-skill', 'pitch-deck');
	if (SHOTS && browserName === 'webkit') await page.screenshot({ path: `${SHOTS}/library.png` });

	await skills.first().getByRole('button', { name: 'Preview' }).click();
	const drawer = page.getByTestId('lib-drawer');
	await expect(drawer).toHaveAttribute('aria-hidden', 'false');
	await expect(drawer.getByTestId('lib-doc')).toContainText('Build a 10–14 slide investor deck');
	await expect(drawer).toContainText('references/');
	await drawer.getByRole('button', { name: 'Use in new design' }).click();

	await expect(page).toHaveURL(/\/\?skill=pitch-deck$/);
	const using = page.getByTestId('home-using');
	await expect(using).toContainText('Skill: Pitch deck');
	await page.getByLabel('Describe your design').fill('Seed deck for a coffee subscription.');
	await page.getByRole('radio', { name: 'Slide deck' }).click();
	await page.getByLabel('Describe your design').press('ControlOrMeta+Enter');
	await expect(page).toHaveURL(/\/studio\/id\d+$/);
	const [create] = await calls(page, 'create_project');
	expect(create.args.input).toMatchObject({ kind: 'deck', skillId: 'pitch-deck' });
	// The studio shows the skill, and it can be dropped.
	await expect(page.getByText('Skill: Pitch deck')).toBeVisible();
	await page.getByRole('button', { name: 'Stop using Pitch deck' }).click();
	await expect(page.getByText('Skill: Pitch deck')).toHaveCount(0);
	expect((await calls(page, 'project_set_skill'))[0].args).toMatchObject({ skillId: null });
});

test('Use a template: Home picks its type and the project starts from its files', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/library');
	await page.getByRole('tab', { name: /Templates/ }).click();
	const pricing = page.locator('article[data-template="pricing"]');
	await expect(pricing).toBeVisible();
	await expect(page.locator('article[data-template="design-system"]')).toHaveCount(0);
	await pricing.getByRole('button', { name: 'Use' }).click();

	await expect(page).toHaveURL(/\/\?template=pricing$/);
	await expect(page.getByTestId('home-using')).toContainText('Template: ');
	await page.getByLabel('Describe your design').fill('Pricing for a note-taking app.');
	await page.getByLabel('Describe your design').press('ControlOrMeta+Enter');
	await expect(page).toHaveURL(/\/studio\/id\d+$/);
	const [create] = await calls(page, 'create_project');
	expect(create.args.input).toMatchObject({ templateId: 'pricing' });
	const files = await page.evaluate(() => {
		const f = (window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake;
		return Object.values(f.repos)[0].files;
	});
	expect(Object.keys(files)).toContain('index.html');
	expect(Object.keys(files)).not.toContain('TEMPLATE.md');
	// The preview is the template, served from its files.
	await expect(page.frameLocator('iframe[title="Design preview"]').locator('body')).not.toBeEmpty();
});

test('craft guides: toggles change what every run includes', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/library');
	await page.getByRole('tab', { name: /Craft guides/ }).click();
	await expect(page.getByTestId('craft-on')).toHaveText('4');
	const before = await page.getByTestId('craft-tokens').textContent();

	await toggle(page, 'Animation discipline');
	await expect(page.getByTestId('craft-on')).toHaveText('5');
	await expect(page.getByTestId('craft-tokens')).not.toHaveText(before!);
	expect((await calls(page, 'library_set_craft')).at(-1)!.args.ids).toContain('motion');

	await toggle(page, 'Typography');
	await expect(page.getByTestId('craft-on')).toHaveText('4');
	expect((await calls(page, 'library_set_craft')).at(-1)!.args.ids).not.toContain('typography');

	await page.getByRole('button', { name: 'Enable all' }).click();
	await expect(page.getByTestId('craft-on')).toHaveText('8');
	// Choices survive a reload (the backend keeps them).
	await page.reload();
	await page.getByRole('tab', { name: /Craft guides/ }).click();
	await expect(page.getByTestId('craft-on')).toHaveText('8');
});

test('add a skill: write one, then import a folder', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/library');
	await expect(page.locator('article[data-skill]').first()).toBeVisible();
	const n = Number(await page.getByTestId('n-skills').textContent());

	await page.getByRole('button', { name: 'Add skill' }).click();
	const modal = page.getByRole('dialog', { name: 'Add a skill' });
	await modal.getByRole('radio', { name: 'Write new' }).click();
	await modal.getByLabel('Name').fill('Release notes');
	await modal.getByLabel('When should the agent use it?').fill('When the brief asks for a changelog.');
	await modal.getByLabel('Instructions').fill('Group changes by Added, Changed and Fixed. Newest release first.');
	await modal.getByRole('button', { name: 'Add skill' }).click();
	await expect(modal).toBeHidden();
	await expect(page.getByTestId('n-skills')).toHaveText(String(n + 1));
	const mine = page.locator('article[data-skill="release-notes"]');
	await expect(mine).toContainText('Mine');
	await mine.click();
	await expect(page.getByTestId('lib-doc')).toContainText('Newest release first.');
	await page.getByTestId('lib-drawer').getByRole('button', { name: 'Close' }).click();

	// A skill folder on disk.
	const dir = join(mkdtempSync(join(tmpdir(), 'kiln-skill-')), 'faq-page');
	mkdirSync(join(dir, 'references'), { recursive: true });
	writeFileSync(
		join(dir, 'SKILL.md'),
		'---\nname: faq-page\ntitle: FAQ page\ndescription: A searchable FAQ with grouped questions.\ncategory: Marketing\n---\n\n# FAQ page\n\nGroup questions by topic.\n'
	);
	writeFileSync(join(dir, 'references/tone.md'), '# Tone\n\nShort answers.\n');
	await setFolder(page, dir);
	await page.getByRole('button', { name: 'Add skill' }).click();
	await modal.getByRole('radio', { name: 'Import folder' }).click();
	await modal.getByRole('button', { name: /Choose a skill folder/ }).click();
	await expect(modal.getByTestId('skill-check')).toContainText('Ready to import');
	await modal.getByRole('button', { name: 'Add skill' }).click();
	await expect(modal).toBeHidden();
	await expect(page.getByTestId('n-skills')).toHaveText(String(n + 2));
	await page.locator('article[data-skill="faq-page"]').click();
	await expect(page.getByTestId('lib-drawer')).toContainText('references/1 file');
});
