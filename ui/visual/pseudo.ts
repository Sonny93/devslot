/**
 * A pseudo language for the tests, never bundled: the English catalog with
 * every letter of its texts replaced. A plain word left on the page is then a
 * text that no catalog holds.
 */

import { i18n } from '@lingui/core';

import { messages } from '#locales/en.po';

const PSEUDO_LOCALE = 'pseudo';

const PLAIN = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ';
const ACCENTED = 'àƀçđéƒǧĥíĵķĺɱñöþɋŕšţüṽŵẋýžÀƁÇĐÉƑǦĤÍĴĶĹṀÑÖÞɊŔŠŢÜṼŴẊÝŽ';

/** The rich text tags of a message (`<0>`, `</0>`) stay as they are. */
const TAG = /(<\/?\d+\/?>)/;

function accent(text: string): string {
	return text
		.split(TAG)
		.map((part) =>
			TAG.test(part)
				? part
				: part.replaceAll(/[a-z]/gi, (letter) =>
						ACCENTED.charAt(PLAIN.indexOf(letter))
					)
		)
		.join('');
}

/** A compiled token is a text, or `[name, type, forms]` for a placeholder. */
function accentToken(token: unknown): unknown {
	if (typeof token === 'string') return accent(token);
	if (!Array.isArray(token)) return token;
	const [name, type, forms] = token;
	if (typeof forms !== 'object' || forms === null) return token;
	const accented = Object.entries(forms).map(([form, value]) => [
		form,
		accentMessage(value),
	]);
	return [name, type, Object.fromEntries(accented)];
}

function accentMessage(message: unknown): unknown {
	if (typeof message === 'string') return accent(message);
	return Array.isArray(message) ? message.map(accentToken) : message;
}

export function activatePseudo(): void {
	const accented = Object.entries(messages).map(([id, message]) => [
		id,
		accentMessage(message),
	]);
	i18n.load(PSEUDO_LOCALE, Object.fromEntries(accented));
	i18n.activate(PSEUDO_LOCALE);
}
