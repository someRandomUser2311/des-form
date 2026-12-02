import { defineConfig, devices } from '@playwright/test';

/**
 * E2E tests run the real canvas (vite dev) against the real preview server code
 * (`preview-devserver`, which shares kiln-preview with the app's protocol handler).
 * WebKit stands in for the app's WKWebView; Chromium covers WebView2.
 */
export default defineConfig({
	testDir: 'tests/e2e',
	fullyParallel: true,
	reporter: [['list']],
	timeout: 30_000,
	use: { baseURL: 'http://localhost:1420', viewport: { width: 1360, height: 860 }, trace: 'retain-on-failure' },
	projects: [
		{ name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1360, height: 860 } } },
		{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1360, height: 860 } } }
	],
	webServer: [
		{ command: 'npm run dev', url: 'http://localhost:1420', reuseExistingServer: true, timeout: 60_000 },
		{
			command: 'cargo run -q -p preview-devserver',
			url: 'http://127.0.0.1:4310/__kiln/bridge.js',
			reuseExistingServer: true,
			timeout: 300_000
		}
	]
});
