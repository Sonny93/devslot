import { canRun, hasOwnServices } from '#actions/availability.ts';
import { ACTIONS, type ActionId } from '#actions/definitions.ts';
import { UNKNOWN_TEXT } from '#format.ts';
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
	const pid = listener.pid ?? UNKNOWN_TEXT;
	return `${pid} ${listener.comm ?? UNKNOWN_TEXT} (port ${listener.port})`;
}

/**
 * What "Tout arrêter" (ds down) stops, in words: the app, the services of the
 * instance, and the processes of the user in its folder that listen on its
 * ports or were started by devslot. Open sessions are never stopped.
 */
export function stopAllDescription(instance: Instance): string {
	const services = (instance.services ?? []).map((service) => service.name);
	const listeners = instance.other_listeners.map(listenerLine);
	const titles = instance.sessions.map(
		(session) => session.title ?? session.id ?? UNKNOWN_TEXT
	);
	const stopped =
		instance.app === undefined ? 'les services' : "l'app et les services";
	const names = services.length > 0 ? ` (${services.join(', ')})` : '';
	const parts = [`Arrête ${stopped}${names}.`];
	if (listeners.length > 0) {
		parts.push(
			`Arrête aussi, s'ils tournent dans son dossier : ${listeners.join(', ')}.`
		);
	}
	if (titles.length > 0) {
		parts.push(
			`Les sessions ouvertes ne sont pas arrêtées : ${titles.join(', ')}.`
		);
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
		label: ACTIONS[id].menu,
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

/**
 * The entries of the menu of a row, in order. `isFree` is false while an action
 * runs on the instance or the interface does not answer.
 */
export function menuEntriesOf(
	instance: Instance,
	isFree: boolean
): MenuEntry[] {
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
		entries.push(plainEntry('journal', 'Voir le journal'));
	}
	entries.push(plainEntry('copy_path', 'Copier le chemin'));
	if (instance.worktree === true) {
		entries.push(plainEntry('remove', 'Supprimer le worktree…', isFree));
	}
	return entries;
}
