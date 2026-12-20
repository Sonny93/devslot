import { lingui } from '@lingui/vite-plugin';
import react from '@vitejs/plugin-react';
import { playwright } from '@vitest/browser-playwright';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

import { servedBundle } from '#ui/vite_plugins/served_bundle.ts';

/** The server of the sandbox in `docs/commands.md`, never the real one. */
const SANDBOX_ORIGIN = 'http://127.0.0.1:29999';

/** Licenses of the bundled packages, shipped beside `ds` by the packages. */
const NOTICES_FILE_NAME = 'THIRD_PARTY_NOTICES.md';

const FRENCH_TEST_SETUP = fileURLToPath(
	new URL('./src/i18n/french_test_setup.ts', import.meta.url)
);

export default defineConfig({
	plugins: [
		react(),
		lingui({ macroTransform: true }),
		servedBundle(NOTICES_FILE_NAME),
	],
	publicDir: false,
	build: {
		modulePreload: false,
		cssCodeSplit: false,
		license: { fileName: NOTICES_FILE_NAME },
		rolldownOptions: {
			output: {
				codeSplitting: false,
				entryFileNames: 'assets/app.js',
				assetFileNames: 'assets/app[extname]',
			},
		},
	},
	server: {
		// The object form keeps the Host and Origin of the dev server, which the
		// server accepts as any loopback port: its checks stay untouched.
		proxy: { '/api': { target: SANDBOX_ORIGIN } },
	},
	test: {
		projects: [
			{
				extends: true,
				test: {
					name: 'unit',
					environment: 'node',
					setupFiles: [FRENCH_TEST_SETUP],
					include: ['src/**/*.spec.ts', 'vite_plugins/**/*.spec.ts'],
				},
			},
			{
				extends: true,
				// Found at first use otherwise, which reloads the page mid-test.
				optimizeDeps: { include: ['axe-core', 'react', 'react-dom/client'] },
				test: {
					name: 'visual',
					include: ['visual/**/*.spec.{ts,tsx}'],
					// One page at a time: every test sets the size of the viewport.
					fileParallelism: false,
					browser: {
						enabled: true,
						headless: true,
						provider: playwright(),
						instances: [{ browser: 'chromium' }],
						screenshotFailures: false,
					},
				},
			},
		],
	},
});
