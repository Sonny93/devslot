import { describe, expect, it } from 'vitest';

import {
	hashForSelection,
	pageFromHash,
	selectionFromHash,
} from '#route/fragment.ts';

describe('fragment', () => {
	it('should keep the selected instance in the fragment', () => {
		expect(selectionFromHash(hashForSelection('app 1&2'))).toBe('app 1&2');
	});

	it.each(['#other=1', '', '#instance=%E0%A4%A'])(
		'should select nothing for %s',
		(hash) => {
			expect(selectionFromHash(hash)).toBeNull();
		}
	);

	it('should open the services page only for its fragment', () => {
		expect(pageFromHash('#services')).toBe('services');
		expect(pageFromHash('#instance=app')).toBe('instances');
	});
});
