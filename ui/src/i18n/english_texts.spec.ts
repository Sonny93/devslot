import { i18n } from '@lingui/core';
import { beforeAll, describe, expect, it } from 'vitest';

import { formatDuration, formatMemory, formatShortClock } from '#format.ts';
import { projectLabel } from '#instances/instances.ts';
import { blockerSentence } from '#removal/sentences.ts';

const AFTERNOON = new Date(2026, 11, 18, 14, 5).getTime();

beforeAll(() => i18n.activate('en'));

describe('formats in English', () => {
	it.each([
		[30_000, 'less than a minute'],
		[5 * 60_000, '5 min'],
		[3 * 3_600_000, '3 h'],
		[2 * 86_400_000, '2 d'],
	])('should format the duration %s as %s', (milliseconds, text) => {
		expect(formatDuration(milliseconds)).toBe(text);
	});

	it('should format memory in MB or GB with a decimal point', () => {
		expect(formatMemory(536_870_912)).toBe('512 MB');
		expect(formatMemory(1_610_612_736)).toBe('1.5 GB');
	});

	it('should read the clock on twelve hours', () => {
		expect(formatShortClock(AFTERNOON)).toMatch(/^0?2:05\sPM$/);
	});

	it('should name the group of the instances without a project', () => {
		expect(projectLabel('(no project)')).toBe('(no project)');
	});
});

describe('plurals in English', () => {
	it.each([
		[0, '0 uncommitted changes.'],
		[1, '1 uncommitted change.'],
		[2, '2 uncommitted changes.'],
	])('should count %s uncommitted changes', (count, sentence) => {
		expect(blockerSentence({ code: 'uncommitted_changes', count })).toBe(
			sentence
		);
	});
});

describe('plurals in French', () => {
	beforeAll(() => i18n.activate('fr'));

	it.each([
		[0, '0 modification non commitée.'],
		[1, '1 modification non commitée.'],
		[2, '2 modifications non commitées.'],
	])('should count %s uncommitted changes', (count, sentence) => {
		expect(blockerSentence({ code: 'uncommitted_changes', count })).toBe(
			sentence
		);
	});
});
