import { minimalstuffPreset } from '@minimalstuff/tooling/oxc/lint';

/** The page of the previous interface, kept as a porting reference. */
const PORTING_REFERENCE = 'src/ui_server/assets/**';

export default minimalstuffPreset({
	react: true,
	vitest: true,
	ignorePatterns: [PORTING_REFERENCE, 'target/**'],
	rules: {
		// The server's content security policy refuses these, and nothing that
		// reaches the page may be read as markup or code.
		'react/no-danger': 'error',
		'no-eval': 'error',
		'no-new-func': 'error',
		'no-script-url': 'error',
		'typescript/no-implied-eval': 'error',
		'no-restricted-properties': [
			'error',
			{ property: 'innerHTML' },
			{ property: 'outerHTML' },
			{ property: 'insertAdjacentHTML' },
			{ object: 'document', property: 'write' },
		],
	},
});
