/** Which language the page speaks, from the choice and the browser. */

const LANGUAGES = ['en', 'fr'] as const;

export type Language = (typeof LANGUAGES)[number];

const LANGUAGE_CHOICES = ['system', 'fr', 'en'] as const;

export type LanguageChoice = (typeof LANGUAGE_CHOICES)[number];

const DEFAULT_LANGUAGE: Language = 'en';

/** Anything but a choice of the selector reads as "follow the browser". */
export function languageChoiceOf(stored: unknown): LanguageChoice {
	return LANGUAGE_CHOICES.find((choice) => choice === stored) ?? 'system';
}

function languageOfTag(tag: string): Language | undefined {
	const [primary] = tag.toLowerCase().split('-');
	return LANGUAGES.find((language) => language === primary);
}

export function languageOf(
	choice: LanguageChoice,
	preferredTags: readonly string[]
): Language {
	if (choice !== 'system') {
		return choice;
	}
	return (
		preferredTags.map(languageOfTag).find((language) => language) ??
		DEFAULT_LANGUAGE
	);
}
