import { minimalstuffPreset } from '@minimalstuff/tooling/oxc/fmt';

export default minimalstuffPreset({
	ignorePatterns: [
		'**/*.md',
		'**/*.toml',
		'plugin/**',
		'.claude-plugin/**',
		'.release-it.json',
		'src/**',
		'tests/**',
		'target/**',
		'pnpm-lock.yaml',
	],
});
