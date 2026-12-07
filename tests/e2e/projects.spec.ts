import { expect, test, type Page } from '@playwright/test';
import { installFakeBackend } from './fake-backend.ts';

const SHOTS = process.env.KILN_SHOTS;

async function shot(page: Page, name: string, browser: string) {
	if (SHOTS && browser === 'webkit') await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

type Call = { cmd: string; args: Record<string, unknown> };

async function calls(page: Page, cmd: string): Promise<Call[]> {
	return page.evaluate((c) => (window as unknown as { __fake: { calls: Call[] } }).__fake.calls.filter((x) => x.cmd === c), cmd);
}

async function diskText(page: Page, path: string): Promise<string> {
	return page.evaluate((p) => {
		const f = (window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake;
		return Object.values(f.repos)[0].files[p];
	}, path);
}

test('home: brief, type and design system create a project and open the studio', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true });
	await page.goto('/');
	await page.getByLabel('Describe your design').fill('Support team dashboard: open tickets, response time trend.');
	await page.getByRole('radio', { name: 'Dashboard' }).click();
	await page.getByRole('button', { name: 'Design system' }).click();
	await page.getByRole('menuitemradio', { name: /Mono/ }).click();
	await expect(page.getByRole('button', { name: 'Design system' })).toContainText('Mono');
	await shot(page, 'home', browserName);
	await page.getByLabel('Describe your design').press('ControlOrMeta+Enter');

	await expect(page).toHaveURL(/\/studio\/id\d+$/);
	await expect(page.locator('.proj-name')).toContainText('Support team dashboard');
	await expect(page.locator('.ds-chip')).toContainText('Mono');
	// No model yet: the brief waits, and the chat says what to set up.
	await expect(page.locator('.chat .callout')).toContainText('No model yet');
	const [create] = await calls(page, 'create_project');
	expect(create.args.input).toMatchObject({ kind: 'dashboard', designSystemId: 'mono' });
	expect((await calls(page, 'set_default_design_system'))[0].args).toEqual({ id: 'mono' });

	// Back home, the project is listed as recent (and in the sidebar).
	await page.getByRole('link', { name: 'Home' }).click();
	await expect(page.locator('.rcard')).toContainText('Support team dashboard');
	await expect(page.locator('.sidebar .recent')).toContainText('Support team dashboard');
});

test('studio: code view autosaves with the base hash, undo and redo follow', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await expect(page.locator('.proj-name')).toContainText('Fieldnote landing');

	await page.getByRole('radio', { name: 'Split' }).click();
	await page.getByRole('tab', { name: 'styles.css' }).click();
	const editor = page.locator('.cm-content');
	await expect(editor).toContainText('margin: 0;');
	const original = await diskText(page, 'styles.css');

	await editor.click();
	await page.keyboard.press('ControlOrMeta+End');
	await page.keyboard.type('\n.hero { padding: 48px; }');
	await expect.poll(() => diskText(page, 'styles.css')).toContain('.hero { padding: 48px; }');
	const writes = await calls(page, 'write_project_file');
	expect(writes[0].args).toMatchObject({ path: 'styles.css' });
	expect(writes[0].args.baseHash).toMatch(/^[0-9a-f]{64}$/);
	await shot(page, 'studio-split', browserName);

	const undo = page.getByRole('button', { name: 'Undo' });
	await expect(undo).toBeEnabled();
	await page.locator('.proj-name').focus(); // ⌘Z outside the editor = project undo
	await page.keyboard.press('ControlOrMeta+z');
	await expect.poll(() => diskText(page, 'styles.css')).toBe(original);
	await expect(editor).not.toContainText('.hero');
	await expect(page.getByRole('button', { name: 'Redo' })).toBeEnabled();

	await page.getByRole('button', { name: 'Redo' }).click();
	await expect(editor).toContainText('.hero { padding: 48px; }');
	await expect(undo).toBeEnabled();

	// Code-only view hides the canvas; viewport and zoom controls only show with it.
	await page.getByRole('radio', { name: 'Code' }).click();
	await expect(page.locator('.canvas-col')).toHaveCount(0);
	await page.getByRole('radio', { name: 'Preview' }).click();
	await page.getByRole('radio', { name: /Mobile · 390/ }).click();
	await expect(page.locator('.url')).toContainText('390 × auto');
	await page.locator('.tool-dock .zoom').click();
	await page.getByRole('menuitemradio', { name: '50%' }).click();
	await expect(page.locator('.tool-dock .zoom')).toContainText('50%');
});

test('studio: a save that lost a race shows the conflict banner', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Fieldnote landing' }).click();
	await page.getByRole('radio', { name: 'Code' }).click();
	await page.getByRole('tab', { name: 'styles.css' }).click();
	await expect(page.locator('.cm-content')).toContainText('margin: 0;');
	// Someone else changes the file after the editor read it.
	await page.evaluate(() => {
		const f = (window as unknown as { __fake: { repos: Record<string, { files: Record<string, string> }> } }).__fake;
		Object.values(f.repos)[0].files['styles.css'] = 'body { margin: 4px; }\n';
	});
	await page.locator('.cm-content').click();
	await page.keyboard.type('/* mine */');
	await expect(page.getByRole('alert')).toContainText('styles.css changed on disk');
	await page.getByRole('button', { name: 'Load disk version' }).click();
	await expect(page.locator('.cm-content')).toContainText('margin: 4px;');
	await expect(page.getByRole('alert')).toHaveCount(0);
});

test('projects: search, filter, list view, rename, duplicate and trash', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/projects');
	await expect(page.locator('.pcard')).toHaveCount(3);
	await expect(page.locator('h1 .count')).toHaveText('3');
	await shot(page, 'projects-grid', browserName);

	await page.getByLabel('Search projects').fill('mono');
	await expect(page.locator('.pcard')).toHaveCount(1);
	await expect(page.locator('.pcard')).toContainText('Ops dashboard');
	await page.getByLabel('Search projects').fill('');
	await page.getByRole('radio', { name: 'Slides' }).click();
	await expect(page.locator('.pcard')).toHaveCount(1);
	await page.getByRole('radio', { name: 'All' }).click();

	await page.getByRole('radio', { name: 'List' }).click();
	await expect(page.locator('.ltable tbody tr')).toHaveCount(3);
	await page.getByRole('radio', { name: 'Grid' }).click();

	await page.getByRole('button', { name: 'More actions for Board deck' }).click();
	await page.getByRole('menuitem', { name: 'Rename' }).click();
	await page.getByRole('dialog').getByLabel('Name').fill('Q4 board deck');
	await page.getByRole('button', { name: 'Rename', exact: true }).click();
	await expect(page.locator('.pcard', { hasText: 'Q4 board deck' })).toBeVisible();

	await page.getByRole('button', { name: 'More actions for Ops dashboard' }).click();
	await page.getByRole('menuitem', { name: 'Duplicate' }).click();
	await expect(page.locator('.pcard', { hasText: 'Ops dashboard copy' })).toBeVisible();

	await page.getByRole('button', { name: 'More actions for Ops dashboard copy' }).click();
	await page.getByRole('menuitem', { name: 'Move to Trash' }).click();
	await expect(page.getByRole('dialog')).toContainText('Move “Ops dashboard copy” to Trash?');
	await page.getByRole('dialog').getByRole('button', { name: 'Move to Trash' }).click();
	await expect(page.locator('.pcard')).toHaveCount(3);
	await expect(page.locator('.pcard', { hasText: 'Ops dashboard copy' })).toHaveCount(0);
});

test('export: ZIP through the save dialog', async ({ page, browserName }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Ops dashboard' }).click();
	await page.getByRole('button', { name: 'Export' }).click();
	await page.getByRole('radio', { name: /ZIP of the folder/ }).click();
	await page.getByRole('button', { name: 'Export…' }).click();
	await expect(page.getByRole('dialog')).toContainText('Exported 3 files');
	await shot(page, 'export-done', browserName);
	const [save] = await calls(page, 'plugin:dialog|save');
	expect((save.args.options as Record<string, unknown>).defaultPath).toBe('ops-dashboard.zip');
	const [zip] = await calls(page, 'export_project_zip');
	expect(zip.args.path).toBe('/Users/test/Desktop/ops-dashboard.zip');
});

test('export: PDF pages and engine, PNG with a resolution', async ({ page }) => {
	await installFakeBackend(page, { onboarded: true, seedProjects: true });
	await page.goto('/projects');
	await page.locator('.pcard', { hasText: 'Ops dashboard' }).click();
	await page.getByRole('button', { name: 'Export' }).click();
	const dialog = page.getByRole('dialog');
	await dialog.getByRole('radio', { name: /^PDF/ }).click();
	await dialog.getByRole('radiogroup', { name: 'Pages' }).getByRole('radio', { name: /A4 pages/ }).click();
	await dialog.getByRole('radiogroup', { name: 'Engine' }).getByRole('radio', { name: 'Chromium-accurate' }).click();
	await dialog.getByRole('button', { name: 'Export…' }).click();
	await expect(dialog.getByTestId('export-done')).toContainText('Exported 2 pages');
	const [pdf] = await calls(page, 'export_project_pdf');
	expect(pdf.args).toMatchObject({ path: '/Users/test/Desktop/ops-dashboard.pdf', options: { layout: 'a4', engine: 'chromium' } });
	await dialog.getByRole('button', { name: 'Done' }).click();

	// The engine choice is remembered; PNG of the first screen at 3×.
	await page.getByRole('button', { name: 'Export' }).click();
	await dialog.getByRole('radio', { name: /^PNG/ }).click();
	await expect(dialog.getByRole('radio', { name: /Selected element/ })).toBeDisabled();
	await dialog.getByRole('radio', { name: /First screen/ }).click();
	await dialog.getByRole('radio', { name: '3×' }).click();
	await dialog.getByRole('button', { name: 'Export…' }).click();
	await expect(dialog.getByTestId('export-done')).toContainText('Exported a PNG');
	const [png] = await calls(page, 'export_project_png');
	expect(png.args).toMatchObject({ path: '/Users/test/Desktop/ops-dashboard-screen.png', options: { target: { kind: 'viewport' }, scale: 3 } });
});
