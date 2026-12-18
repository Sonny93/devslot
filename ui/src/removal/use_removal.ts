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

async function removeInstance(
	name: string,
	digest: string
): Promise<RecordedRemoval> {
	const answer = await postRemoval(name, digest);
	const outcomeNow = () => removalOutcomeOf(name, answer);
	const { removal } = outcomeNow();
	const isInstanceGone = removal.kind === 'removed';
	return { outcomeNow, removal, at: Date.now(), isInstanceGone };
}

/**
 * The removal shares the mutation key of the actions: one at a time on an
 * instance. It goes on once the window closes, and ends in a toast then.
 */
export function useRemoval(name: string, close: () => void): UseRemovalReturn {
	const client = useQueryClient();
	const { snapshot, isOffline, showSection } = usePage();
	const preview = usePreview(name);
	const [answer, setAnswer] = useState<RecordedRemoval | null>(null);
	const isShown = useIsShown();
	const pending = usePendingAction(name);

	const report = (outcome: RecordedRemoval) => {
		if (outcome.isInstanceGone) leaveSelection(name);
		if (isShown() && !outcome.isInstanceGone) {
			setAnswer(outcome);
			if (outcome.removal.kind === 'changed') void preview.refetch();
			return;
		}
		if (isShown()) close();
		toastOutcome(name, outcome.outcomeNow(), () => {
			focusRow(name);
			showSection(name, 'last_action');
		});
	};
	const run = ({ digest }: { digest: string }) => removeInstance(name, digest);
	const { mutate } = useMutation(
		instanceMutationOptions(client, name, run, report)
	);

	const blockedBy = blockedByOf(name, {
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
		const mutationKey = actionKeyOf(name);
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
