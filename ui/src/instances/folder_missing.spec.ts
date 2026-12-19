import { describe, expect, it } from 'vitest';

import { canRun, primaryActionOf } from '#actions/availability.ts';
import { menuEntriesOf } from '#actions/menu_entries.ts';
import { buildInstance } from '#instances/instance_factory.ts';
import { appStatus, isInactive } from '#instances/instances.ts';
import { logAvailabilityOf } from '#logs/logs.ts';

const gone = buildInstance({ folder: 'missing' });

describe('an instance whose folder is missing', () => {
	it('should be said so whatever its app does', () => {
		expect(appStatus(gone, '')).toMatchObject({ kind: 'gone' });
	});

	it('should offer no action, no address and no log', () => {
		expect(primaryActionOf(gone)).toEqual({ kind: 'none' });
		expect(canRun(gone, 'restart')).toBe(false);
		expect(canRun(gone, 'stop')).toBe(false);
		expect(logAvailabilityOf(gone)).toBe('none');
	});

	it.each([true, false, null])(
		'should offer only its removal when worktree is %s',
		(worktree) => {
			const entries = menuEntriesOf({ ...gone, worktree }, true);

			expect(entries.map((entry) => entry.id)).toEqual(['remove']);
		}
	);

	it('should not count as inactive', () => {
		const idle = { ...gone, app: undefined, last_activity: '2026-01-01' };

		expect(isInactive(idle, '2026-12-19T00:00:00Z')).toBe(false);
	});
});
