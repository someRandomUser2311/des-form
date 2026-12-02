import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

export default ts.config(
	{
		ignores: [
			'build/',
			'.svelte-kit/',
			'target/',
			'src-tauri/',
			'crates/',
			'design/',
			'node_modules/',
			'src/lib/ipc/bindings.ts'
		]
	},
	js.configs.recommended,
	...ts.configs.recommended,
	...svelte.configs.recommended,
	{
		languageOptions: { globals: { ...globals.browser, ...globals.node } }
	},
	{
		files: ['**/*.svelte', '**/*.svelte.ts'],
		languageOptions: { parserOptions: { parser: ts.parser } }
	},
	{
		rules: {
			// SvelteKit uses plain hrefs for in-app links in a static SPA; resolve() adds nothing here.
			'svelte/no-navigation-without-resolve': 'off'
		}
	}
);
