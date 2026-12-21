/**
 * Mounts every state in the pseudo language, where each text of the catalogs
 * loses its plain letters: a plain word left is a text written in the code.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
	animationsEnd,
	JOURNAL_LINES,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import maquette from '#ui/visual/fixtures/maquette.json' with { type: 'json' };
import servicesOnly from '#ui/visual/fixtures/services_only.json' with { type: 'json' };
import { showApp, STATES } from '#ui/visual/states.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const WIDE_AND_NARROW = [1440, 390];

/** Fields of the fixtures that hold a code, which the page has to translate. */
const CODE_FIELDS = new Set(['code', 'failure', 'family', 'kind', 'state']);

/** The words the page leaves as they are, whatever the language. */
const TECHNICAL_WORDS = ['devslot', 'pid', 'SMTP', 'Ctrl'];
const LANGUAGE_NAMES = ['Français', 'English'];
/** `@minimalstuff/ui` keeps its English labels outside French. */
const LIBRARY_LABELS = [
	'Notifications',
	'Close notification',
	'Show navigation',
];
/** The command of a preview in a terminal, never translated. */
const COMMAND_SELECTOR = '.refusal-box code';

const READ_ATTRIBUTES = ['aria-label', 'title', 'placeholder'];
const PLAIN_WORD = /[a-z]{3,}/i;

function dataOf(value: unknown, field = ''): string[] {
	if (typeof value === 'string') {
		return CODE_FIELDS.has(field) ? [] : [value];
	}
	if (typeof value !== 'object' || value === null) return [];
	return Object.entries(value).flatMap(([key, child]) =>
		dataOf(child, Array.isArray(value) ? field : key)
	);
}

/** What the answers of the tests hold, the longest first. */
const EXEMPTED = [
	...dataOf([maquette, servicesOnly]),
	...JOURNAL_LINES,
	'pnpm dev',
	'Error: port 20200 is already in use',
	'chore/old-ui-cleanup',
	...TECHNICAL_WORDS,
	...LANGUAGE_NAMES,
	...LIBRARY_LABELS,
]
	.filter((text) => PLAIN_WORD.test(text))
	.toSorted((first, second) => second.length - first.length);

function hasPlainWord(text: string): boolean {
	/* A toast keeps a name on one line, with non-breaking hyphens. */
	const rest = EXEMPTED.reduce(
		(remaining, data) => remaining.replaceAll(data, ' '),
		text.replaceAll('\u2011', '-')
	);
	return PLAIN_WORD.test(rest);
}

function textsOf(root: Element): string[] {
	const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
	const texts: string[] = [];
	while (walker.nextNode()) {
		const parent = walker.currentNode.parentElement;
		if (parent?.closest(`style, script, ${COMMAND_SELECTOR}`)) continue;
		texts.push(walker.currentNode.textContent ?? '');
	}
	for (const attribute of READ_ATTRIBUTES) {
		for (const element of root.querySelectorAll(`[${attribute}]`)) {
			texts.push(element.getAttribute(attribute) ?? '');
		}
	}
	return texts;
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe.each(STATES)('state $name in the pseudo language', (state) => {
	const { arrange, hash, reach } = state;

	it.each(WIDE_AND_NARROW)(
		'should show no untranslated word at %ipx',
		async (width) => {
			arrange?.();
			await showApp(width, 'light', hash, 'pseudo');
			await reach?.();
			await animationsEnd();

			expect(textsOf(document.body).filter(hasPlainWord)).toEqual([]);
		}
	);
});
