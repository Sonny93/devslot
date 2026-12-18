import { describe, expect, it } from 'vitest';

import { languageChoiceOf, languageOf } from '#i18n/language.ts';

describe('languageChoiceOf', () => {
	it.each(['system', 'fr', 'en'])(
		'should keep the stored choice %s',
		(stored) => {
			expect(languageChoiceOf(stored)).toBe(stored);
		}
	);

	it.each([null, '', 'de', 'FR', 1])(
		'should follow the browser when %s is stored',
		(stored) => {
			expect(languageChoiceOf(stored)).toBe('system');
		}
	);
});

describe('languageOf', () => {
	it.each([
		[['fr-CA'], 'fr'],
		[['en-US'], 'en'],
		[['FR-fr'], 'fr'],
		[['de'], 'en'],
		[['de', 'fr'], 'fr'],
		[['de', 'en-GB', 'fr'], 'en'],
		[['frr'], 'en'],
		[[], 'en'],
	])('should read the browser languages %j as %s', (tags, language) => {
		expect(languageOf('system', tags)).toBe(language);
	});

	it.each(['fr', 'en'] as const)(
		'should keep the chosen language %s whatever the browser prefers',
		(choice) => {
			expect(languageOf(choice, ['de', 'en', 'fr'])).toBe(choice);
		}
	);
});
