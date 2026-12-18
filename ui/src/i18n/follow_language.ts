/** The active language of the page: its catalog, `<html lang>` and the choice. */

import { i18n } from '@lingui/core';
import { useSyncExternalStore } from 'react';

import {
	type LanguageChoice,
	languageChoiceOf,
	languageOf,
} from '#i18n/language.ts';
import { messages as englishMessages } from '#locales/en.po';
import { messages as frenchMessages } from '#locales/fr.po';

export const LANGUAGE_STORAGE_KEY = 'devslot.ui.language';

const listeners = new Set<() => void>();
let currentChoice: LanguageChoice = 'system';

i18n.load({ en: englishMessages, fr: frenchMessages });

/** A browser can refuse its storage: the choice then lasts as long as the page. */
function storedChoice(): LanguageChoice {
	try {
		return languageChoiceOf(localStorage.getItem(LANGUAGE_STORAGE_KEY));
	} catch {
		return 'system';
	}
}

function storeChoice(choice: LanguageChoice): void {
	try {
		localStorage.setItem(LANGUAGE_STORAGE_KEY, choice);
	} catch {
		return;
	}
}

function activateLanguage(): void {
	const language = languageOf(currentChoice, navigator.languages);
	document.documentElement.lang = language;
	i18n.activate(language);
}

/** To call before the first render. Returns what stops following the browser. */
export function followLanguage(): () => void {
	currentChoice = storedChoice();
	activateLanguage();
	window.addEventListener('languagechange', activateLanguage);
	return () => window.removeEventListener('languagechange', activateLanguage);
}

export function chooseLanguage(choice: LanguageChoice): void {
	currentChoice = choice;
	storeChoice(choice);
	activateLanguage();
	for (const notify of listeners) notify();
}

function subscribe(notify: () => void) {
	listeners.add(notify);
	return () => void listeners.delete(notify);
}

export function useLanguageChoice(): LanguageChoice {
	return useSyncExternalStore(subscribe, () => currentChoice);
}
