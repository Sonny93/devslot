import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, t } from '@lingui/core/macro';

export type ActionId = 'start' | 'restart' | 'stop' | 'stop-all';

type ActionTexts = { pending: MessageDescriptor; menu: MessageDescriptor };

/** The id of an action is also the route of the server that runs it. */
export const ACTIONS: Record<ActionId, ActionTexts> = {
	start: { pending: msg`Starting…`, menu: msg`Start` },
	restart: { pending: msg`Restarting…`, menu: msg`Restart the app` },
	stop: { pending: msg`Stopping…`, menu: msg`Stop the app` },
	'stop-all': { pending: msg`Stopping everything…`, menu: msg`Stop all` },
};

/** What the page can be waiting for on an instance. */
export type PendingId = ActionId | 'remove';

export function pendingLabelOf(pendingId: PendingId): string {
	return pendingId === 'remove'
		? t`Removing…`
		: i18n._(ACTIONS[pendingId].pending);
}
