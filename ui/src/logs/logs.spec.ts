import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import type { Instance } from '#instances/types.ts';
import {
	lineToneOf,
	logAvailabilityOf,
	logOutcomeOf,
	logTextOf,
} from '#logs/logs.ts';

describe('logAvailabilityOf', () => {
	it.each<[string, string, Partial<Instance>]>([
		['none', 'there is no app', { app: undefined }],
		['readable', 'devslot runs the app', {}],
		['readable', 'the state is unknown', { app: null }],
		[
			'out_of_devslot',
			'the app runs outside devslot',
			{
				app: { state: 'stopped', since: null },
				other_listeners: [{ port: 20100, pid: 1, comm: 'node' }],
			},
		],
	])('should be %s when %s', (expected, _case, overrides) => {
		expect(logAvailabilityOf(buildInstance(overrides))).toBe(expected);
	});
});

describe('logTextOf', () => {
	it('should join the lines with line breaks for the clipboard', () => {
		expect(logTextOf(['a', 'b', ''])).toBe('a\nb\n');
	});
});

describe('lineToneOf', () => {
	it.each([
		['[error] boom', 'bad'],
		['[fatal] boot failed', 'bad'],
		['[warn] slow', 'warn'],
		['ready', null],
	])('should colour %j as %j', (line, tone) => {
		expect(lineToneOf(line)).toBe(tone);
	});
});

describe('logOutcomeOf', () => {
	it.each([[['one', 'two']], [[]]])(
		'should return the lines %j of a successful answer',
		(lines) => {
			const body = { ok: true, result: { lines } };

			expect(logOutcomeOf('web', { status: 200, body })).toEqual({
				kind: 'ready',
				lines,
			});
		}
	);

	it.each([
		['the connection is lost', 0, null],
		['lines are not a list', 200, { ok: true, result: { lines: 'no' } }],
	])(
		'should be an error, never an empty journal, when %s',
		(_case, status, body) => {
			expect(logOutcomeOf('web', { status, body }).kind).toBe('error');
		}
	);

	it.each([
		[404, 'unknown_instance', "web n'existe plus"],
		[503, 'outdated', 'ds ui stop && ds ui start'],
		[429, undefined, 'occupé'],
	])(
		'should name the cause of a read refused with %i',
		(status, error, cause) => {
			const body = { ok: false, error };

			const outcome = logOutcomeOf('web', { status, body });

			expect(outcome).toMatchObject({
				kind: 'error',
				message: expect.stringContaining(cause) as unknown,
			});
		}
	);
});
