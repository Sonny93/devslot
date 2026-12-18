export type ActionId = 'start' | 'restart' | 'stop' | 'stop-all';

/** The id of an action is also the route of the server that runs it. */
export const ACTIONS: Record<ActionId, { pending: string; menu: string }> = {
	start: { pending: 'Démarrage…', menu: 'Démarrer' },
	restart: { pending: 'Redémarrage…', menu: "Redémarrer l'app" },
	stop: { pending: 'Arrêt…', menu: "Arrêter l'app" },
	'stop-all': { pending: 'Arrêt complet…', menu: 'Tout arrêter' },
};

/** What the page can be waiting for on an instance. */
export type PendingId = ActionId | 'remove';

export function pendingLabelOf(pendingId: PendingId): string {
	return pendingId === 'remove' ? 'Suppression…' : ACTIONS[pendingId].pending;
}
