import { i18n } from '@lingui/core';
import { beforeAll, describe, expect, it } from 'vitest';

import {
	baseText,
	isPushed,
	landingDateText,
	remoteBranchText,
} from '#projects/landing.ts';

beforeAll(() => {
	i18n.loadAndActivate({ locale: 'en', messages: {} });
});

describe('a landing', () => {
	it.each(['pushed', 'not-needed'])(
		'should count %s as on the remote',
		(base) => {
			expect(isPushed(base)).toBe(true);
		}
	);

	it.each(['not-pushed(network)', 'disabled', 'no-remote'])(
		'should not count %s as on the remote',
		(base) => {
			expect(isPushed(base)).toBe(false);
		}
	);

	it.each([
		['not-pushed(non-fast-forward)', 'the remote base has moved on'],
		['disabled', 'pushing is off'],
		['not-pushed(cosmic-rays)', 'cosmic-rays'],
	])('should give the reason of %s', (base, reason) => {
		expect(baseText(base)).toContain(reason);
	});

	it.each([
		['deleted', 'remote branch deleted'],
		['absent', ''],
	])('should say what became of a %s remote branch', (word, text) => {
		expect(remoteBranchText(word)).toBe(text);
	});

	it('should keep a date it cannot read as it is', () => {
		expect(landingDateText('soon')).toBe('soon');
	});
});
