import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';

import {
	type RecordedOutcome,
	actionKeyOf,
	instanceMutationOptions,
} from '#actions/action_options.ts';
import { blockedByOf } from '#actions/availability.ts';
import { toastOutcome } from '#actions/toast_outcome.ts';
import { usePendingAction } from '#actions/use_action_history.ts';
import { postRemoval } from '#api.ts';
import { focusRow } from '#instances/list/focus_row.ts';
import { usePage } from '#page/page_context.ts';
import { canRemove } from '#removal/preview.ts';
import {
	type RemovalOutcome,
	removalOutcomeOf,
} from '#removal/removal_outcome.ts';
import {
	type BlockedBy,
	type RemovalStage,
	removalStageOf,
} from '#removal/removal_stage.ts';
import { type RemovalSubject, checkoutIdOf } from '#removal/removal_subject.ts';
import { useIsShown } from '#removal/use_is_shown.ts';
import { usePreview } from '#removal/use_preview.ts';
import { leaveSelection } from '#route/leave_selection.ts';

type RecordedRemoval = Omit<RecordedOutcome, 'outcomeNow'> & {
	outcomeNow: () => RemovalOutcome;
	removal: RemovalOutcome['removal'];
};

type UseRemovalReturn = {
	stage: RemovalStage;
	blockedBy: BlockedBy;
	confirm: () => void;
	readAgain: () => void;
};

async function removeSubject(
	{ key, name, kind }: Readonly<RemovalSubject>,
	digest: string
): Promise<RecordedRemoval> {
	const answer = await postRemoval(key, digest);
	const hasBranch = kind !== 'leftover';
	const outcomeNow = () => removalOutcomeOf(name, answer, { hasBranch });
	const { removal } = outcomeNow();
	const isInstanceGone = removal.kind === 'removed';
	return { outcomeNow, removal, at: Date.now(), isInstanceGone };
}

/**
 * The removal shares the mutation key of the actions: one at a time on an
 * instance or a folder. It goes on once the window closes, and ends in a toast
 * then.
 */
export function useRemoval(
	subject: Readonly<RemovalSubject>,
	close: () => void
): UseRemovalReturn {
	const { key, name } = subject;
	const client = useQueryClient();
	const { snapshot, isOffline, showSection } = usePage();
	const preview = usePreview(subject);
	const [answer, setAnswer] = useState<RecordedRemoval | null>(null);
	const isShown = useIsShown();
	const pending = usePendingAction(key);

	const report = (outcome: RecordedRemoval) => {
		if (outcome.isInstanceGone) leaveSelection(key);
		if (isShown() && !outcome.isInstanceGone) {
			setAnswer(outcome);
			if (outcome.removal.kind === 'changed') void preview.refetch();
			return;
		}
		if (isShown()) close();
		/* A folder without instance has no panel to show the detail in. */
		const showDetail = () => {
			focusRow(key);
			showSection(key, 'last_action');
		};
		toastOutcome(
			name,
			outcome.outcomeNow(),
			checkoutIdOf(key) === null ? showDetail : undefined
		);
	};
	const run = ({ digest }: { digest: string }) =>
		removeSubject(subject, digest);
	const { mutate } = useMutation(
		instanceMutationOptions(client, key, run, report)
	);

	const blockedBy = blockedByOf(key, {
		isOffline,
		isPending: pending !== null,
		runningActions: snapshot.actions,
	});
	const stage = removalStageOf({
		preview: preview.isFetching ? undefined : preview.data,
		isRemoving: pending === 'remove',
		answer: answer?.outcomeNow() ?? null,
	});

	const confirm = () => {
		const mutationKey = actionKeyOf(key);
		const isBusy = client.isMutating({ mutationKey, exact: true }) > 0;
		if (stage.id !== 'ready' || isBusy || blockedBy !== null) return;
		if (!canRemove(stage.preview)) return;
		setAnswer(null);
		mutate({ digest: stage.preview.digest ?? '' });
	};

	return {
		stage,
		blockedBy,
		confirm,
		readAgain: () => void preview.refetch(),
	};
}
