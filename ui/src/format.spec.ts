import { describe, expect, it } from 'vitest';

import {
	elapsedMilliseconds,
	foldText,
	formatDuration,
	formatMemory,
	pluralize,
	safeLink,
	ticketDomain,
} from '#format.ts';

describe('safeLink', () => {
	it('should link an https ticket', () => {
		expect(safeLink('https://www.notion.so/page', 'ticket')).toBe(
			'https://www.notion.so/page'
		);
	});

	it.each([
		'http://example.com/t/1',
		// oxlint-disable-next-line no-script-url -- the refused input under test
		'javascript:alert(1)',
		'not a url',
		'https://user:secret@example.com/',
	])('should keep the ticket %s as plain text', (text) => {
		expect(safeLink(text, 'ticket')).toBeNull();
	});

	it.each(['http://localhost:3000', 'http://app-feature.localhost:20100/'])(
		'should link the local address %s',
		(text) => {
			expect(safeLink(text, 'local')).not.toBeNull();
		}
	);

	it.each([
		'http://example.com:3000',
		'http://localhost.evil.com:3000',
		'http://evil.com/.localhost:3000',
		'https://localhost:3000',
		'http://localhost',
		'http://a.b.localhost:3000',
	])('should keep the address %s as plain text', (text) => {
		expect(safeLink(text, 'local')).toBeNull();
	});

	it('should accept the tunneler scheme only for a tunneler link', () => {
		expect(safeLink('tunneler://open?host=x', 'tunneler')).not.toBeNull();
		expect(safeLink('tunneler://open?host=x', 'ticket')).toBeNull();
	});
});

describe('formats', () => {
	it('should give the domain of a ticket', () => {
		expect(ticketDomain('https://www.notion.so/page')).toBe('www.notion.so');
		expect(ticketDomain('nope')).toBeNull();
	});

	it.each([
		[30_000, "moins d'une minute"],
		[5 * 60_000, '5 min'],
		[3 * 3_600_000, '3 h'],
		[12 * 86_400_000, '12 j'],
		[null, ''],
	])('should format the duration %s as %s', (milliseconds, text) => {
		expect(formatDuration(milliseconds)).toBe(text);
	});

	it('should measure elapsed time against the read time and never go negative', () => {
		const readAt = '2026-12-17T12:00:00Z';
		expect(elapsedMilliseconds('2026-12-17T10:00:00Z', readAt)).toBe(7_200_000);
		expect(elapsedMilliseconds('2026-12-17T13:00:00Z', readAt)).toBe(0);
		expect(elapsedMilliseconds(null, readAt)).toBeNull();
	});

	it('should format memory in Mo or Go', () => {
		expect(formatMemory(38_797_312)).toBe('37 Mo');
		expect(formatMemory(1_610_612_736)).toBe('1,5 Go');
		expect(formatMemory(null)).toBe('');
	});

	it('should fold case and accents', () => {
		expect(foldText('Équipes')).toBe('equipes');
	});

	it('should use the plural from two', () => {
		expect(pluralize(1, 'app', 'apps')).toBe('1 app');
		expect(pluralize(2, 'app', 'apps')).toBe('2 apps');
	});
});
