import { lingui } from '@lingui/vite-plugin';
import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

const fromHere = (path: string) =>
	fileURLToPath(new URL(path, import.meta.url));

/** The components of the interface, answered in the page instead of by a server. */
export default defineConfig({
	root: fromHere('.'),
	base: './',
	plugins: [react(), lingui({ macroTransform: true })],
	publicDir: false,
	resolve: {
		alias: [
			{ find: /^#api\.ts$/, replacement: fromHere('./fake_api.ts') },
			{
				find: /^#removal\/preview_content\.tsx$/,
				replacement: fromHere('./preview_content.tsx'),
			},
		],
	},
	build: {
		outDir: fromHere('../out/mockup'),
		emptyOutDir: true,
		modulePreload: false,
		cssCodeSplit: false,
		rolldownOptions: {
			output: {
				codeSplitting: false,
				entryFileNames: 'assets/mockup.js',
				assetFileNames: 'assets/mockup[extname]',
			},
		},
	},
});
