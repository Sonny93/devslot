import { describe, expect, it } from 'vitest';

import { readMachineName } from '#read_machine_name.ts';

describe('readMachineName', () => {
	it('should return the machine name when the answer carries one', () => {
		expect(readMachineName({ result: { machine: 'bmax' } })).toBe('bmax');
	});

	it.each([
		null,
		'bmax',
		{},
		{ result: null },
		{ result: { machine: '' } },
		{ result: { machine: 12 } },
	])('should return null when the answer is %j', (answer) => {
		expect(readMachineName(answer)).toBeNull();
	});
});
