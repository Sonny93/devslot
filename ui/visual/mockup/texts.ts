/** The texts of the mockup in the active language. French is the reference. */

import { useLingui } from '@lingui/react';

import { english } from '#ui/visual/mockup/texts_en.ts';
import { type Plural, type Texts, french } from '#ui/visual/mockup/texts_fr.ts';

export type { Texts };

export function textsOf(locale: string): Texts {
	return locale === 'fr' ? french : english;
}

export function countText(
	{ locale }: Texts,
	forms: Plural,
	count: number
): string {
	const form = new Intl.PluralRules(locale).select(count);
	return (form === 'one' ? forms.one : forms.other).replace('#', `${count}`);
}

export function useTexts(): Texts {
	const { i18n } = useLingui();
	return textsOf(i18n.locale);
}
