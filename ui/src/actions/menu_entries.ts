import { i18n } from '@lingui/core';
import { t } from '@lingui/core/macro';

import { canRun, hasOwnServices } from '#actions/availability.ts';
import { ACTIONS, type ActionId } from '#actions/definitions.ts';
import { unknownText } from '#format.ts';
import { isFolderMissing } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { logAvailabilityOf } from '#logs/logs.ts';

type MenuEntryId = ActionId | 'journal' | 'copy_path' | 'remove';

export type MenuEntry = {
	id: MenuEntryId;
	label: string;
	isEnabled: boolean;
	description: string | null;
};

function listenerLine(listener: Instance['other_listeners'][number]): string {
	const pid = listener.pid ?? unknownText();
	const { port } = listener;
	return `${pid} ${listener.comm ?? unknownText()} (${t`port ${port}`})`;
}

/**
 * What "Stop all" (ds down) stops, in words: the app, the services of the
 * instance, and the processes of the user in its folder that listen on its
 * ports or were started by devslot. Open sessions are never stopped.
 */
export function stopAllDescription(instance: Instance): string {
	const services = (instance.services ?? []).map((service) => service.name);
	const listeners = instance.other_listeners.map(listenerLine).join(', ');
	const titles = instance.sessions
		.map((session) => session.title ?? session.id ?? unknownText())
		.join(', ');
	const names = services.length > 0 ? ` (${services.join(', ')})` : '';
	const parts = [
		instance.app === undefined
			? t`Stops the services${names}.`
			: t`Stops the app and the services${names}.`,
	];
	if (listeners !== '') {
		parts.push(t`Also stops, if they run in its folder: ${listeners}.`);
	}
	if (titles !== '') {
		parts.push(t`Open sessions are not stopped: ${titles}.`);
	}
	return parts.join(' ');
}

function actionEntry(
	instance: Instance,
	id: ActionId,
	isFree: boolean
): MenuEntry {
	return {
		id,
		label: i18n._(ACTIONS[id].menu),
		isEnabled: isFree && canRun(instance, id),
		description: id === 'stop-all' ? stopAllDescription(instance) : null,
	};
}

function plainEntry(
	id: MenuEntryId,
	label: string,
	isEnabled = true
): MenuEntry {
	return { id, label, isEnabled, description: null };
}

function removeEntry(instance: Instance, isFree: boolean): MenuEntry {
	const label =
		instance.worktree === true
			? t`Remove the worktree…`
			: t`Remove the instance…`;
	return plainEntry('remove', label, isFree);
}

/**
 * The entries of the menu of a row, in order. `isFree` is false while an action
 * runs on the instance or the interface does not answer. No removal is offered
 * behind a broken link: its folder may hold work git cannot check.
 */
export function menuEntriesOf(
	instance: Instance,
	isFree: boolean,
	isBrokenLink = false
): MenuEntry[] {
	if (isFolderMissing(instance)) {
		return [removeEntry(instance, isFree)];
	}
	const entries: MenuEntry[] = [];
	if (instance.app !== undefined) {
		entries.push(
			actionEntry(instance, 'restart', isFree),
			actionEntry(instance, 'stop', isFree)
		);
	}
	if (hasOwnServices(instance)) {
		entries.push(actionEntry(instance, 'stop-all', isFree));
	}
	if (logAvailabilityOf(instance) !== 'none') {
		entries.push(plainEntry('journal', t`View the log`));
	}
	entries.push(plainEntry('copy_path', t`Copy the path`));
	if (instance.worktree === true && !isBrokenLink) {
		entries.push(removeEntry(instance, isFree));
	}
	return entries;
}
