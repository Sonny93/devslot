import { describe, expect, it } from 'vitest';

import { lastLineOf, outcomeOf } from '#actions/outcome.ts';

describe('outcomeOf', () => {
	it('should report a successful action', () => {
		const body = { ok: true, output: '' };

		expect(outcomeOf('stop', 'web', { status: 200, body })).toEqual({
			kind: 'success',
			message: 'app de web arrêtée',
			output: '',
		});
	});

	it.each([
		['start', 'Services de web démarrés'],
		['stop-all', 'Services de web arrêtés'],
	] as const)(
		'should speak of the services for a successful %s without app',
		(actionId, message) => {
			const answer = { status: 200, body: { ok: true } };

			expect(outcomeOf(actionId, 'web', answer, 'services').message).toBe(
				message
			);
		}
	);

	it('should treat a lost answer as an unknown result, never a failure', () => {
		const outcome = outcomeOf('start', 'web', { status: 0, body: null });

		expect(outcome.kind).toBe('unknown');
		expect(outcome.message).toContain('Résultat inconnu');
		expect(outcome.hint).toBe('Relecture en cours');
	});

	it('should word a busy instance as a refusal of a second action', () => {
		const body = { ok: false, error: 'instance_busy', output: '' };

		expect(outcomeOf('start', 'web', { status: 409, body })).toEqual({
			kind: 'busy',
			message: 'Une action est déjà en cours sur web',
			output: '',
		});
	});

	it('should keep the last journal lines of an app that failed to start', () => {
		const body = { ok: false, error: 'app_failed', output: 'boom\nline2' };

		expect(outcomeOf('start', 'web', { status: 502, body })).toEqual({
			kind: 'failure',
			message: "L'app de web n'a pas démarré",
			output: 'boom\nline2',
		});
	});

	it('should name the action that failed for an unknown error', () => {
		const body = { ok: false, error: 'constructor' };

		const outcome = outcomeOf('restart', 'web', { status: 500, body });

		expect(outcome.message).toBe('Le redémarrage de web a échoué');
	});
});

describe('lastLineOf', () => {
	it.each([
		['one\ntwo\n', 'two'],
		['', ''],
	])('should sum %j up as %j', (output, expected) => {
		expect(lastLineOf(output)).toBe(expected);
	});
});
