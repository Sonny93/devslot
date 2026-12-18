import { minimalstuffPreset } from '@minimalstuff/tooling/knip';

export default minimalstuffPreset({
	entry: ['ui/src/main.tsx', 'scripts/*.mjs'],
	project: ['ui/**/*.{ts,tsx}', 'scripts/**/*.mjs'],
	vite: { config: 'ui/vite.config.ts' },
	vitest: { config: 'ui/vite.config.ts' },
});
