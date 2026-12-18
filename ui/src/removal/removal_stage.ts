/** Where the removal window stands, and what it says about it. */

import { i18n } from '@lingui/core';
import { msg, t } from '@lingui/core/macro';

import {
	type Preview,
	type PreviewOutcome,
	canRemove,
} from '#removal/preview.ts';
import type { RemovalOutcome } from '#removal/removal_outcome.ts';
import type { Blocker } from '#removal/sentences.ts';

export type BlockedBy = 'busy' | 'offline' | null;

export type RemovalStage =
	| { id: 'loading' }
	| { id: 'ready' | 'removing'; preview: Preview; notice: string }
	| { id: 'refused'; message: string; blockers: Blocker[]; path: string }
	| { id: 'error' | 'ended'; message: string; output: string };

type StageInput = {
	/** `undefined` while the preview is read, or read again. */
	preview: PreviewOutcome | undefined;
	isRemoving: boolean;
	answer: RemovalOutcome | null;
};

export const CHANGED_NOTICE = msg`The worktree changed since the preview: nothing was removed. Here is the new preview.`;

const UNKNOWN_RESULT_MESSAGE = msg`The result is unknown: the removal may still be running. Close this window and look at the list once it is read again.`;

const BLOCK_NOTES = {
	offline: msg`The interface no longer answers: the removal is impossible for now.`,
	busy: msg`An action is already running on this instance: wait for it to end.`,
};

/** A changed worktree shows its new preview, every other answer its own end. */
function answeredStage(
	answer: RemovalOutcome,
	preview: PreviewOutcome | undefined
): RemovalStage {
	const { message, output, removal } = answer;
	if (removal.kind === 'refused') {
		const path = preview?.kind === 'ready' ? (preview.preview.path ?? '') : '';
		return { id: 'refused', message, blockers: removal.blockers, path };
	}
	return {
		id: 'ended',
		message:
			removal.kind === 'unknown' ? i18n._(UNKNOWN_RESULT_MESSAGE) : message,
		output,
	};
}

export function removalStageOf({
	preview,
	isRemoving,
	answer,
}: Readonly<StageInput>): RemovalStage {
	const hasChanged = answer?.removal.kind === 'changed';
	if (answer !== null && !hasChanged) return answeredStage(answer, preview);
	if (preview === undefined) return { id: 'loading' };
	if (preview.kind === 'error') {
		return { id: 'error', message: preview.message, output: preview.output };
	}
	return {
		id: isRemoving && !hasChanged ? 'removing' : 'ready',
		preview: preview.preview,
		notice: hasChanged ? i18n._(CHANGED_NOTICE) : '',
	};
}

export function isConfirmable(stage: RemovalStage): boolean {
	return (
		(stage.id === 'ready' || stage.id === 'removing') &&
		canRemove(stage.preview)
	);
}

export function isRefusal(stage: RemovalStage): boolean {
	return (
		stage.id === 'refused' ||
		(stage.id === 'ready' && !canRemove(stage.preview))
	);
}

export function blockNoteOf(
	stage: RemovalStage,
	blockedBy: BlockedBy
): string | null {
	return stage.id === 'ready' && isConfirmable(stage) && blockedBy !== null
		? i18n._(BLOCK_NOTES[blockedBy])
		: null;
}

/** What the live region of the window says when the stage changes. */
export function statusOf(
	name: string,
	stage: RemovalStage,
	blockedBy: BlockedBy
): string {
	switch (stage.id) {
		case 'loading':
			return t`Reading the preview of ${name}`;
		case 'removing':
			return t`Removing ${name}`;
		case 'ready': {
			const verdict = canRemove(stage.preview)
				? t`the removal is possible`
				: t`devslot would refuse this removal`;
			return [
				stage.notice,
				t`Preview of ${name}: ${verdict}.`,
				blockNoteOf(stage, blockedBy),
			]
				.filter(Boolean)
				.join(' ');
		}
		case 'refused':
		case 'error':
		case 'ended':
			return stage.message;
	}
}
