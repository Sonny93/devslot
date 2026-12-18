import { defineConfig } from '@lingui/cli';
import { formatter } from '@lingui/format-po';

export default defineConfig({
	locales: ['en', 'fr'],
	sourceLocale: 'en',
	catalogs: [
		{
			path: '<rootDir>/ui/src/locales/{locale}',
			include: ['<rootDir>/ui/src'],
			exclude: ['**/*.spec.ts'],
		},
	],
	format: formatter({ lineNumbers: false }),
});
