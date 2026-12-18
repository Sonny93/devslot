import { useLingui } from '@lingui/react/macro';
import { Select } from '@minimalstuff/ui';

import { chooseLanguage, useLanguageChoice } from '#i18n/follow_language.ts';
import { languageChoiceOf } from '#i18n/language.ts';

export function LanguageSelect() {
	const { t } = useLingui();
	const choice = useLanguageChoice();
	const options = [
		{ value: 'system', label: t`Browser language` },
		{ value: 'fr', label: 'Français' },
		{ value: 'en', label: 'English' },
	];

	return (
		<Select
			wrapperClassName="side-language"
			label={t`Language`}
			options={options}
			value={choice}
			onChange={(event) => chooseLanguage(languageChoiceOf(event.target.value))}
		/>
	);
}
