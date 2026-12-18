import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

import { servedBundle } from '#ui/vite_plugins/served_bundle.ts';

/** The server of the sandbox in `docs/commands.md`, never the real one. */
const SANDBOX_ORIGIN = 'http://127.0.0.1:29999';

/** Licenses of the bundled packages, shipped beside `ds` by the packages. */
const NOTICES_FILE_NAME = 'THIRD_PARTY_NOTICES.md';

export default defineConfig({
	plugins: [react(), servedBundle(NOTICES_FILE_NAME)],
	publicDir: false,
	build: {
		modulePreload: false,
		cssCodeSplit: false,
		license: { fileName: NOTICES_FILE_NAME },
		rolldownOptions: {
			output: {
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
					include: ['src/**/*.spec.ts', 'vite_plugins/**/*.spec.ts'],
				},
			},
		],
	},
});
