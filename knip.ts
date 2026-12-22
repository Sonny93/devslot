import { minimalstuffPreset } from '@minimalstuff/tooling/knip';

export default minimalstuffPreset({
	entry: [
		'ui/src/main.tsx',
		'scripts/*.mjs',
		// Reached through the aliases of the mockup build.
		'ui/visual/mockup/fake_api.ts',
		'ui/visual/mockup/preview_content.tsx',
	],
	project: ['ui/**/*.{ts,tsx}', 'scripts/**/*.mjs'],
	vite: { config: 'ui/vite.config.ts' },
	vitest: { config: 'ui/vite.config.ts' },
});
