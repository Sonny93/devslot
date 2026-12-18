import { describe, expect, it } from 'vitest';

import type { Snapshot } from '#instances/types.ts';
import { bannerMessage, classifyAnswer, nextReading } from '#state/reading.ts';

const SNAPSHOT: Snapshot = {
	ui_version: 1,
	machine: 'bmax',
	read_at: '2026-12-17T12:00:00Z',
	listing: {},
};
const GOOD_ANSWER = { status: 200, body: { ok: true, result: SNAPSHOT } };
const LOST_ANSWER = { status: 0, body: null };

describe('classifyAnswer', () => {
	it('should see no failure in a usable answer', () => {
		expect(classifyAnswer(GOOD_ANSWER)).toBeNull();
	});

	it.each([
		LOST_ANSWER,
		{ status: 200, body: { ok: false } },
		{ status: 429, body: { ok: false, error: 'busy' } },
	])('should call $status with $body unreachable', (answer) => {
		expect(classifyAnswer(answer)).toEqual({ kind: 'unreachable' });
	});

	it('should keep the output of a listing failure', () => {
		const body = { ok: false, error: 'listing_failed', output: 'boom' };
		expect(classifyAnswer({ status: 503, body })).toEqual({
			kind: 'listing_failed',
			output: 'boom',
		});
	});

	it('should recognize an outdated server', () => {
		const body = { ok: false, error: 'outdated' };
		expect(classifyAnswer({ status: 503, body })).toEqual({ kind: 'outdated' });
	});

	it('should ask for a reload when the server speaks a newer version', () => {
		const body = { ok: true, result: { ui_version: 2 } };
		expect(classifyAnswer({ status: 200, body })).toEqual({
			kind: 'newer_version',
		});
	});
});

describe('nextReading', () => {
	it('should keep the last state and the first failure time while reads fail', () => {
		const read = nextReading(undefined, GOOD_ANSWER, 1);
		const lost = nextReading(read, LOST_ANSWER, 2);
		const stillLost = nextReading(lost, LOST_ANSWER, 3);

		expect(stillLost).toEqual({
			snapshot: SNAPSHOT,
			failure: { kind: 'unreachable' },
			failingSince: 2,
		});
	});

	it('should clear the failure at the first successful read', () => {
		const lost = nextReading(undefined, LOST_ANSWER, 1);

		expect(nextReading(lost, GOOD_ANSWER, 2)).toEqual({
			snapshot: SNAPSHOT,
			failure: null,
			failingSince: null,
		});
	});
});

describe('bannerMessage', () => {
	it.each([
		['unreachable', /ne répond plus.*12:00:00/],
		['outdated', /ds ui stop && ds ui start.*12:00:00/],
		['newer_version', /rechargez la page.*12:00:00/],
	] as const)('should word %s with the last successful read', (kind, text) => {
		expect(bannerMessage({ kind }, '12:00:00')).toMatch(text);
	});

	it('should not mention a read that never happened', () => {
		const failure = { kind: 'listing_failed', output: '' } as const;
		expect(bannerMessage(failure, '')).toBe('ds ls a échoué.');
	});
});
