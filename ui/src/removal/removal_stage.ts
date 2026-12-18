/** Where the removal window stands, and what it says about it. */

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

export const CHANGED_NOTICE =
	"Le worktree a changé depuis l'aperçu : rien n'a été supprimé. Voici le nouvel aperçu.";

const UNKNOWN_RESULT_MESSAGE =
	'Le résultat est inconnu : la suppression continue peut-être. Fermez cette fenêtre et regardez la liste après sa relecture.';

const BLOCK_NOTES = {
	offline:
		"L'interface ne répond plus : la suppression est impossible pour l'instant.",
	busy: 'Une action est déjà en cours sur cette instance : attendez sa fin.',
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
		message: removal.kind === 'unknown' ? UNKNOWN_RESULT_MESSAGE : message,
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
		notice: hasChanged ? CHANGED_NOTICE : '',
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
		? BLOCK_NOTES[blockedBy]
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
			return `Lecture de l'aperçu de ${name}`;
		case 'removing':
			return `Suppression de ${name} en cours`;
		case 'ready': {
			const verdict = canRemove(stage.preview)
				? 'la suppression est possible'
				: 'devslot refuserait cette suppression';
			return [
				stage.notice,
				`Aperçu de ${name} : ${verdict}.`,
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
