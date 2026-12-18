import { i18n } from '@lingui/core';
import { useMutation, useQueryClient } from '@tanstack/react-query';

import {
	actionKeyOf,
	instanceActionOptions,
	type RecordedOutcome,
} from '#actions/action_options.ts';
import { ACTIONS, type ActionId } from '#actions/definitions.ts';
import { toastOutcome } from '#actions/toast_outcome.ts';
import { focusRow } from '#instances/list/focus_row.ts';
import { usePage } from '#page/page_context.ts';

/** Runs an action of the instance. A second click launches nothing. */
export function useInstanceAction(name: string): (actionId: ActionId) => void {
	const client = useQueryClient();
	const { announce, showSection } = usePage();
	const showDetail = () => {
		focusRow(name);
		showSection(name, 'last_action');
	};
	const report = (outcome: RecordedOutcome) =>
		toastOutcome(name, outcome.outcomeNow(), showDetail);
	const { mutate } = useMutation(instanceActionOptions(client, name, report));

	return (actionId) => {
		const mutationKey = actionKeyOf(name);
		if (client.isMutating({ mutationKey, exact: true }) > 0) return;
		announce(`${i18n._(ACTIONS[actionId].pending)} ${name}`);
		mutate(actionId);
	};
}
