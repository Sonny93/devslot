import { describe, expect, it } from 'vitest';

import {
	canRemove,
	previewOutcomeOf,
	sortedBlockers,
} from '#removal/preview.ts';
import { buildPreview } from '#removal/preview_factory.ts';

describe('sortedBlockers', () => {
	it('should put unexamined first and keep the order of the others', () => {
		const sorted = sortedBlockers([
			{ code: 'locked' },
			{ code: 'uncommitted_changes' },
			{ code: 'unexamined' },
		]);

		expect(sorted.map(({ code }) => code)).toEqual([
			'unexamined',
			'locked',
			'uncommitted_changes',
		]);
	});
});

describe('canRemove', () => {
	it.each([undefined, '', '../x', '0123456789abcde', '0123456789ABCDEF'])(
		'should refuse the digest %s',
		(digest) => {
			expect(canRemove(buildPreview({ digest }))).toBe(false);
		}
	);

	it('should refuse a removable preview that lists a blocker', () => {
		const preview = buildPreview({ blockers: [{ code: 'locked' }] });

		expect(canRemove(preview)).toBe(false);
	});
});

describe('previewOutcomeOf', () => {
	it('should read a preview and sort its blockers', () => {
		const result = buildPreview({
			removable: false,
			blockers: [{ code: 'locked' }, { code: 'unexamined' }],
		});

		const outcome = previewOutcomeOf('a', {
			status: 200,
			body: { ok: true, result },
		});

		expect(outcome).toMatchObject({
			kind: 'ready',
			preview: { blockers: [{ code: 'unexamined' }, { code: 'locked' }] },
		});
	});

	it.each([
		[200, { ok: true, result: { removable: 'yes' } }],
		[200, null],
		[500, { ok: false, error: 'failed' }],
	])('should not read the answer %i %o as a preview', (status, body) => {
		expect(previewOutcomeOf('a', { status, body }).kind).toBe('error');
	});

	it('should say that the instance is gone or the server busy', () => {
		const gone = { status: 404, body: { error: 'unknown_instance' } };

		expect(previewOutcomeOf('a', gone)).toMatchObject({
			message: "a n'existe plus",
		});
		expect(previewOutcomeOf('a', { status: 429, body: {} })).toMatchObject({
			message: 'Le serveur est occupé : réessayez dans un instant',
		});
	});
});
