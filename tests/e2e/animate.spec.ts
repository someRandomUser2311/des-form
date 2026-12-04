import { expect, test, type Page } from '@playwright/test';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { installFakeBackend } from './fake-backend.ts';

/**
 * M11 exit criterion: the animate.html flows on a real project, and every edit
 * regenerates the code live. preview-devserver serves the page in timeline mode
 * and saves timeline edits with the same Rust code as the app's motion_write.
 */

const FIXTURE = join(import.meta.dirname, '../fixtures/coffee-site');
const DEVSERVER = 'http://127.0.0.1:4310';

const SPEC = {
	version: 1,
	scenes: [
		{
			id: 'intro',
			trigger: { type: 'load' },
			tracks: [
				{
					id: 'title-in',
					selector: '.title',
					delay: 0.1,
					duration: 0.6,
					easing: 'smooth',
					keyframes: [
						{ offset: 0, opacity: 0, y: 24 },
						{ offset: 1, opacity: 1, y: 0 }
					]
				}
			]
		},
		{
			id: 'beans-reveal',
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

const FILES = ['index.html', 'styles.css', 'motion.json', 'motion.css', 'motion.js'];

/** A copy of the coffee site with the spec applied, opened in the Studio's Animate mode. */
async function animateSite(page: Page, edit?: (dir: string) => void) {
	const dir = mkdtempSync(join(tmpdir(), 'kiln-animate-'));
	cpSync(FIXTURE, dir, { recursive: true });
	const { id } = (await post('/api/open', { path: dir })) as { id: string };
	const out = (await post('/api/motion', { projectId: id, spec: SPEC })) as { ok: boolean; result: string };
	expect(out.ok, out.result).toBe(true);
	edit?.(dir);
	const files: Record<string, string> = {};
	for (const f of FILES) files[f] = readFileSync(join(dir, f), 'utf8');
	await installFakeBackend(page, { onboarded: true, agentModel: true, linked: { id, name: 'Coffee', files } });
	await page.setViewportSize({ width: 1440, height: 940 });
	await page.goto(`/studio/${id}`);
	await expect(frameOf(page).locator('h1.title')).toBeVisible();
	await page.getByRole('radio', { name: 'Animate' }).click();
	await expect(page.getByLabel('Timeline')).toBeVisible();
	return { dir, id };
}

const frameOf = (page: Page) => page.frameLocator('iframe[title="Design preview"]');
const spec = (dir: string) => JSON.parse(readFileSync(join(dir, 'motion.json'), 'utf8'));
const styleOf = (page: Page, sel: string, prop: string) => frameOf(page).locator(sel).first().evaluate((e, p) => getComputedStyle(e).getPropertyValue(p), prop);
const opacityOf = (page: Page, sel: string) => styleOf(page, sel, 'opacity').then(Number);

/** Click the ruler at `t` seconds. */
async function scrub(page: Page, t: number) {
	const ruler = page.getByTestId('ruler');
	const pps = Number(await page.getByLabel('Zoom', { exact: true }).inputValue());
	const box = (await ruler.boundingBox())!;
	await page.mouse.click(box.x + t * pps, box.y + box.height / 2);
}

test.describe('Animate mode', () => {
	test('scrubs the real motion of the page, with the generated code left out', async ({ page }) => {
		await animateSite(page);
		// Timeline mode: the iframe loads /~t/, so motion.css/js don't run and the bridge drives the motion.
		await expect(page.locator('iframe[title="Design preview"]')).toHaveAttribute('src', /\/~t\/index\.html/);
		await expect(page.getByLabel('Scene')).toHaveValue('intro');
		await expect(page.locator('.tl-row[data-track="title-in"]')).toContainText('.title');
		await expect(page.getByTestId('readout')).toContainText('0.00s / 0.90s');

		// Before the delay: the first keyframe. Halfway: moving. After: at rest.
		await expect.poll(() => opacityOf(page, 'h1.title')).toBe(0);
		await scrub(page, 0.4);
		await expect.poll(() => opacityOf(page, 'h1.title')).toBeGreaterThan(0.2);
		await expect.poll(() => opacityOf(page, 'h1.title')).toBeLessThan(1);
		await scrub(page, 0.85);
		await expect.poll(() => opacityOf(page, 'h1.title')).toBe(1);
		await expect(page.getByTestId('readout')).toContainText('0.85s');

		// Arrow keys step 10 ms (⇧ 100 ms); Space plays to the end.
		await page.getByLabel('Timeline').click({ position: { x: 600, y: 10 } });
		await page.keyboard.press('ArrowLeft');
		await expect(page.getByTestId('readout')).toContainText('0.84s');
		await page.keyboard.press('Shift+ArrowLeft');
		await expect(page.getByTestId('readout')).toContainText('0.74s');
		await page.getByRole('button', { name: 'Restart' }).click();
		await expect(page.getByTestId('readout')).toContainText('0.90s / 0.90s', { timeout: 4000 });
		await expect.poll(() => opacityOf(page, 'h1.title')).toBe(1);

		// The scroll scene: its staggered cards, one row each when expanded.
		await page.getByLabel('Scene').selectOption('beans-reveal');
		await expect(page.locator('.tl-row[data-track="bean-cards"]')).toContainText('×3');
		await page.getByRole('button', { name: 'Show children' }).click();
		await expect(page.locator('[data-child="bean-cards"]')).toHaveCount(3);
		await expect(page.locator('[data-child="bean-cards"]').nth(2)).toContainText('+0.16s');
		await expect.poll(() => opacityOf(page, '.card:nth-child(3)')).toBe(0);

		// Back to Design: the page runs its real motion code again.
		await page.getByRole('radio', { name: 'Design' }).click();
		await expect(page.locator('iframe[title="Design preview"]')).not.toHaveAttribute('src', /~t/);
	});

	test('dragging a bar and a keyframe rewrites motion.json and the generated CSS', async ({ page }) => {
		const { dir } = await animateSite(page);
		const pps = Number(await page.getByLabel('Zoom', { exact: true }).inputValue());
		const bar = page.locator('[data-bar="title-in"]');
		const b = (await bar.boundingBox())!;
		await page.mouse.move(b.x + 20, b.y + b.height / 2);
		await page.mouse.down();
		await page.mouse.move(b.x + 20 + 0.2 * pps, b.y + b.height / 2, { steps: 6 });
		await page.mouse.up();
		await expect.poll(() => spec(dir).scenes[0].tracks[0].delay).toBeCloseTo(0.3, 2);
		await expect.poll(() => readFileSync(join(dir, 'motion.css'), 'utf8')).toContain('300ms');
		// The inspector follows the selected track.
		await expect(page.getByTestId('track-selector')).toHaveText('.title');
		await expect(page.getByLabel('Delay')).toHaveValue('0.30');

		// The last diamond sets the duration.
		const last = page.locator('[data-kd="title-in:1"]');
		const k = (await last.boundingBox())!;
		await page.mouse.move(k.x + k.width / 2, k.y + k.height / 2);
		await page.mouse.down();
		await page.mouse.move(k.x + k.width / 2 + 0.2 * pps, k.y + k.height / 2, { steps: 6 });
		await page.mouse.up();
		await expect.poll(() => spec(dir).scenes[0].tracks[0].duration).toBeCloseTo(0.8, 2);
		await expect(page.getByTestId('readout')).toContainText('/ 1.30s');
		// Each drag is one save, labelled for History.
		const writes = () => page.evaluate(() => (window as unknown as { __fake: { motionWrites: { label: string }[] } }).__fake.motionWrites.map((w) => w.label));
		await expect.poll(writes).toEqual(['Moved .title on the timeline', 'Retimed .title on the timeline']);
	});

	test('the inspector edits easing, keyframes and trigger, and regenerates the code', async ({ page }) => {
		const { dir } = await animateSite(page);
		await page.locator('.tl-row[data-track="title-in"] .tl-label').click();
		await expect(page.getByTestId('perf')).toContainText('Compositor-friendly');

		await page.getByRole('button', { name: 'overshoot' }).click();
		await expect.poll(() => spec(dir).scenes[0].tracks[0].easing).toBe('overshoot');
		await expect.poll(() => readFileSync(join(dir, 'motion.css'), 'utf8')).toContain('cubic-bezier(0.34, 1.56, 0.64, 1)');

		// A spring: the duration follows its settle time, and the CSS gets linear().
		await page.getByRole('radio', { name: 'Spring' }).click();
		await expect.poll(() => spec(dir).scenes[0].tracks[0].easing).toEqual({ spring: { stiffness: 300, damping: 20, mass: 1 } });
		await expect.poll(() => readFileSync(join(dir, 'motion.css'), 'utf8')).toMatch(/linear\(0, /);
		await page.getByRole('radio', { name: 'Curve' }).click();
		await expect.poll(() => spec(dir).scenes[0].tracks[0].easing).toBe('emphasized');

		// Keyframe values, and another property (blur repaints: the perf note says so).
		await page.getByLabel('Keyframe 1 y').fill('40');
		await page.getByLabel('Keyframe 1 y').press('Enter');
		await expect.poll(() => spec(dir).scenes[0].tracks[0].keyframes[0].y).toBe(40);
		await page.getByLabel('Animate another property').selectOption('blur');
		await expect.poll(() => spec(dir).scenes[0].tracks[0].keyframes[0].blur).toBe(0);
		await page.getByLabel('Keyframe 1 blur').fill('6');
		await page.getByLabel('Keyframe 1 blur').press('Enter');
		await expect(page.getByTestId('perf')).toContainText('Repaints every frame');
		await expect(page.locator('.tl-row[data-track="title-in"] .perf')).toHaveClass(/paint/);

		// The Code tab shows the generated block for the track.
		await page.getByRole('tab', { name: 'Code' }).click();
		await expect(page.getByTestId('motion-code').locator('.cl.hl').first()).toContainText('kiln:begin track:title-in');

		// Moving to another trigger moves the track into that scene.
		await page.getByRole('tab', { name: 'Animation' }).click();
		await page.getByLabel('Trigger').selectOption('hover');
		await expect.poll(() => spec(dir).scenes.map((s: { trigger: { type: string } }) => s.trigger.type)).toEqual(['scroll', 'hover']);
		await expect(page.getByLabel('Scene')).toHaveValue('hover-title');
	});

	test('presets apply to the selected element, making the scene their trigger needs', async ({ page }) => {
		const { dir } = await animateSite(page);
		await frameOf(page).locator('a.button').click();
		await expect(page.getByText('No animation in “Page load”')).toBeVisible();
		await page.getByRole('tab', { name: 'Presets' }).click();
		await expect(page.locator('[data-preset]')).toHaveCount(14);
		await page.locator('[data-preset="press"]').click();
		await expect.poll(() => spec(dir).scenes.map((s: { id: string }) => s.id)).toEqual(['intro', 'beans-reveal', 'press-button']);
		const press = spec(dir).scenes[2];
		expect(press.trigger).toEqual({ type: 'press', target: '.button' });
		expect(press.tracks[0]).toMatchObject({ selector: '.button', easing: { spring: { stiffness: 420, damping: 14, mass: 1 } } });
		await expect(page.getByLabel('Scene')).toHaveValue('press-button');
		await expect(page.getByTestId('track-selector')).toHaveText('.button');
		await expect.poll(() => readFileSync(join(dir, 'motion.js'), 'utf8')).toContain('kmPress');

		// Add animation: a fade up for the selected element in the current scene.
		await page.getByLabel('Scene').selectOption('intro');
		await frameOf(page).locator('p.lede').click();
		await page.getByRole('button', { name: 'Add animation' }).click();
		await expect.poll(() => spec(dir).scenes[0].tracks.map((t: { selector: string }) => t.selector)).toEqual(['.title', '.lede']);

		// Clicking an animated element selects its track.
		await frameOf(page).locator('h1.title').click();
		await expect(page.getByTestId('track-selector')).toHaveText('.title');
		await expect(page.locator('[data-motion-box]').first()).toBeVisible();

		// Reduced motion: each track's fallback plays (opacity only).
		await page.locator('.rm-toggle').click();
		await expect(page.getByRole('checkbox', { name: 'Reduced motion' })).toBeChecked();
		await expect(page.getByText('Previewing reduced motion')).toBeVisible();
		await scrub(page, 0.05);
		await expect.poll(() => styleOf(page, 'h1.title', 'transform')).toBe('none');
	});

	test('hand-edited motion code is read-only on the timeline until regenerated', async ({ page }) => {
		const { dir } = await animateSite(page, (d) => {
			const css = readFileSync(join(d, 'motion.css'), 'utf8');
			writeFileSync(join(d, 'motion.css'), css.replace(/(kiln:begin track:title-in [0-9a-f]+ \*\/\n)/, '$1/* tuned by hand */\n'));
		});
		await expect(page.locator('.tl-row[data-track="title-in"] [aria-label="Custom code"], .tl-row[data-track="title-in"] .tl-bar.custom')).toHaveCount(1);
		const bar = page.locator('[data-bar="title-in"]');
		const b = (await bar.boundingBox())!;
		await page.mouse.move(b.x + 20, b.y + b.height / 2);
		await page.mouse.down();
		await page.mouse.move(b.x + 120, b.y + b.height / 2, { steps: 4 });
		await page.mouse.up();
		await expect(page.getByText("is custom code: it's read-only on the timeline")).toBeVisible();
		expect(spec(dir).scenes[0].tracks[0].delay).toBe(0.1);
		await page.getByRole('button', { name: 'Replace with generated code' }).click();
		await expect.poll(() => readFileSync(join(dir, 'motion.css'), 'utf8')).not.toContain('tuned by hand');
		await expect(page.locator('.tl-row[data-track="title-in"] .tl-bar.custom')).toHaveCount(0);
	});

	test('holds :hover on an element: the hover scene at rest and the page\'s own :hover styles', async ({ page }) => {
		await animateSite(page, (d) => {
			writeFileSync(join(d, 'styles.css'), readFileSync(join(d, 'styles.css'), 'utf8') + '\n.hero .button:hover { background-color: rgb(1, 2, 3); }\n');
			const s = spec(d);
			s.scenes.push({
				id: 'btn-hover',
				trigger: { type: 'hover' },
				tracks: [{ id: 'btn-lift', selector: '.button', duration: 0.2, easing: 'smooth', keyframes: [{ offset: 0, y: 0 }, { offset: 1, y: -4 }] }]
			});
			writeFileSync(join(d, 'motion.json'), JSON.stringify(s, null, 2));
		});
		const bg = () => styleOf(page, '.button', 'background-color');
		const resting = await bg();

		// The title has no hover scene: its :hover styles show, with a note.
		await page.locator('.tl-row[data-track="title-in"] .tl-label').click();
		await page.getByRole('group', { name: 'Preview state' }).getByRole('button', { name: ':hover' }).click();
		await expect(page.getByText('No :hover animation on .title yet')).toBeVisible();
		await expect(frameOf(page).locator('h1.title')).toHaveAttribute('data-kiln-force', 'hover');
		await page.getByRole('group', { name: 'Preview state' }).getByRole('button', { name: ':hover' }).click();
		await expect(frameOf(page).locator('h1.title')).not.toHaveAttribute('data-kiln-force', /hover/);

		// The button's hover scene: shown at its end, with the page's :hover rule applied.
		await page.getByLabel('Scene').selectOption('btn-hover');
		await page.locator('.tl-row[data-track="btn-lift"] .tl-label').click();
		const chip = page.getByRole('group', { name: 'Preview state' }).getByRole('button', { name: ':hover' });
		await chip.click();
		await expect(page.getByText('Holding .button:hover')).toBeVisible();
		await expect(chip).toHaveAttribute('aria-pressed', 'true');
		await expect(page.getByTestId('readout')).toContainText('0.20s');
		await expect.poll(bg).toBe('rgb(1, 2, 3)');
		await expect.poll(() => styleOf(page, '.button', 'transform')).toContain('-4');
		// Its ancestors are hovered too, like with a real pointer.
		await expect(frameOf(page).locator('section.hero')).toHaveAttribute('data-kiln-force', 'hover');

		// Restart lets go.
		await page.getByRole('button', { name: 'Restart' }).click();
		await expect(chip).toHaveAttribute('aria-pressed', 'false');
		await expect.poll(bg).toBe(resting);
	});

	test('a comment pinned to a moment of a track goes to the Motion agent with that moment', async ({ page }) => {
		await animateSite(page);
		// Double-click the title's lane at 0.40s.
		const lane = page.locator('.tl-row[data-track="title-in"] .tl-lane');
		const box = (await lane.boundingBox())!;
		const pps = Number(await page.getByLabel('Zoom', { exact: true }).inputValue());
		await page.mouse.dblclick(box.x + 0.4 * pps, box.y + box.height / 2);
		const pop = page.getByTestId('time-comment');
		await expect(pop).toContainText('@ 0.40s');
		await expect(pop).toContainText('.title');
		await expect(page.getByTestId('readout')).toContainText('0.40s');
		await pop.getByLabel('Comment').fill('The title arrives too late: overlap it with the eyebrow.');
		await pop.getByRole('button', { name: 'Pin comment' }).click();
		await expect(page.getByText('Comment #1 pinned at 0.40s')).toBeVisible();
		const marker = page.locator('.tl-row[data-track="title-in"] .cmark[data-cm="1"]');
		await expect(marker).toBeVisible();
		const stored = await page.evaluate(() => Object.values((window as unknown as { __fake: { comments: Record<string, { motion: unknown; targets: unknown[] }[]> } }).__fake.comments).flat()[0]);
		expect(stored.motion).toEqual({ sceneId: 'intro', trackId: 'title-in', at: 0.4, selector: '.title' });
		expect(stored.targets).toEqual([]);

		// Its marker opens it at that moment; Send hands it to the Motion role.
		await scrub(page, 0.8);
		await marker.click();
		await expect(page.getByTestId('readout')).toContainText('0.40s');
		await expect(pop).toContainText('overlap it with the eyebrow');
		await pop.getByRole('button', { name: 'Send' }).click();
		await expect(pop).toBeHidden();
		const sendCall = () => page.evaluate(() => (window as unknown as { __fake: { calls: { cmd: string; args: { request: { comments: { id: string; frames: string[] }[] } } }[] } }).__fake.calls.find((c) => c.cmd === 'agent_send'));
		await expect.poll(async () => (await sendCall())?.args.request.comments.length).toBe(1);
		const send = await sendCall();
		expect(send?.args.request.comments[0].frames).toEqual([]);
		await expect(page.getByText('1 timeline comment').first()).toBeVisible();
	});

	test('warns about layout-heavy tracks in the scene', async ({ page }) => {
		await animateSite(page, (d) => {
			const s = spec(d);
			s.scenes[0].tracks[0].keyframes = [
				{ offset: 0, width: '10px' },
				{ offset: 1, width: '200px' }
			];
			writeFileSync(join(d, 'motion.json'), JSON.stringify(s, null, 2));
		});
		await expect(page.getByTestId('perf-warn')).toContainText('title-in animates width or height');
		await page.getByLabel('Scene').selectOption('beans-reveal');
		await expect(page.getByTestId('perf-warn')).toHaveCount(0);
	});
});
