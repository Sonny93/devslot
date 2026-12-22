import { describe, expect, it } from 'vitest';

import { removalOutcomeOf } from '#removal/removal_outcome.ts';

describe('removalOutcomeOf', () => {
	it('should speak of no branch once a leftover is gone', () => {
		const result = { outcome: 'removed', branch: 'kept' };

		const outcome = removalOutcomeOf(
			'a',
			{ status: 200, body: { ok: true, result } },
			{ hasBranch: false }
		);

		expect(outcome.message).toBe('a supprimé');
	});

	it('should say that the worktree is gone and what became of its branch', () => {
		const result = { outcome: 'removed', branch: 'kept', warnings: ['x'] };

		const outcome = removalOutcomeOf('a', {
			status: 200,
			body: { ok: true, result },
		});

		expect(outcome).toMatchObject({
			kind: 'success',
			message: 'a supprimé, branche gardée',
			output: 'x',
			removal: { kind: 'removed' },
		});
	});

	it('should ask for a new preview when the worktree changed', () => {
		const result = { outcome: 'refused', code: 'changed', blockers: [] };

		const outcome = removalOutcomeOf('a', { status: 409, body: { result } });

		expect(outcome.removal.kind).toBe('changed');
	});

	it('should name the code of a refusal that lists no blocker', () => {
		const result = { outcome: 'refused', code: 'locked', blockers: [] };

		const outcome = removalOutcomeOf('a', { status: 409, body: { result } });

		expect(outcome.removal).toEqual({
			kind: 'refused',
			blockers: [{ code: 'locked' }],
		});
	});

	it('should show the message and the output of a failed removal', () => {
		const body = {
			ok: false,
			error: 'failed',
			output: 'git said no',
			result: { outcome: 'failed', message: 'boom' },
		};

		expect(removalOutcomeOf('a', { status: 500, body })).toMatchObject({
			kind: 'failure',
			message: 'boom',
			output: 'git said no',
		});
	});

	it('should treat a busy instance as busy and a lost answer as unknown', () => {
		const busy = { status: 409, body: { error: 'instance_busy' } };

		expect(removalOutcomeOf('a', busy).removal.kind).toBe('busy');
		expect(removalOutcomeOf('a', { status: 0, body: null }).kind).toBe(
			'unknown'
		);
	});
});
