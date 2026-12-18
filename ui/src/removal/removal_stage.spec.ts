import { i18n } from '@lingui/core';
import { describe, expect, it } from 'vitest';

import type { PreviewOutcome } from '#removal/preview.ts';
import { buildPreview } from '#removal/preview_factory.ts';
import { removalOutcomeOf } from '#removal/removal_outcome.ts';
import {
	CHANGED_NOTICE,
	blockNoteOf,
	isConfirmable,
	removalStageOf,
	statusOf,
} from '#removal/removal_stage.ts';

const PREVIEW: PreviewOutcome = { kind: 'ready', preview: buildPreview() };

function refusalOf(code: string) {
	const result = { outcome: 'refused', code, blockers: [] };
	return removalOutcomeOf('app', { status: 409, body: { result } });
}

function stageWhile(isRemoving: boolean) {
	return removalStageOf({ preview: PREVIEW, isRemoving, answer: null });
}

describe('removalStageOf', () => {
	it('should be loading until the preview is read', () => {
		const stage = removalStageOf({
			preview: undefined,
			isRemoving: false,
			answer: null,
		});

		expect(stage.id).toBe('loading');
		expect(isConfirmable(stage)).toBe(false);
	});

	it('should show the new preview with its notice when the worktree changed', () => {
		const stage = removalStageOf({
			preview: PREVIEW,
			isRemoving: true,
			answer: refusalOf('changed'),
		});

		const notice = i18n._(CHANGED_NOTICE);
		expect(stage).toMatchObject({ id: 'ready', notice });
		expect(statusOf('app', stage, null)).toBe(
			`${notice} Aperçu de app : la suppression est possible.`
		);
	});

	it('should keep the path of the preview for a refused removal', () => {
		const stage = removalStageOf({
			preview: PREVIEW,
			isRemoving: true,
			answer: refusalOf('locked'),
		});

		expect(stage).toMatchObject({
			id: 'refused',
			path: buildPreview().path,
		});
	});

	it('should say that a lost result is unknown', () => {
		const stage = removalStageOf({
			preview: PREVIEW,
			isRemoving: false,
			answer: removalOutcomeOf('app', { status: 0, body: null }),
		});

		expect(statusOf('app', stage, null)).toContain('Le résultat est inconnu');
	});
});

describe('blockNoteOf', () => {
	it.each([
		['offline' as const, 'ne répond plus'],
		['busy' as const, 'attendez sa fin'],
	])('should say why a possible removal is %s', (blockedBy, reason) => {
		expect(blockNoteOf(stageWhile(false), blockedBy)).toContain(reason);
	});

	it('should say nothing while the removal runs', () => {
		expect(blockNoteOf(stageWhile(true), 'busy')).toBeNull();
	});
});
