import type { ActionId } from '#actions/definitions.ts';
import type { Answer } from '#api.ts';

export type Outcome = {
	kind: 'success' | 'failure' | 'busy' | 'unknown';
	message: string;
	/** A second sentence, too long for the title of a toast. */
	hint?: string;
	output: string;
};

/** What an action of the instance acts on: services alone without an app. */
export type ActionTarget = 'app' | 'services';

type ActionBody = { ok?: unknown; error?: unknown; output?: unknown };
type Sentence = (name: string) => string;

const SUCCESS_TEXTS: Record<ActionId, Sentence> = {
	start: (name) => `${name} en marche`,
	restart: (name) => `app de ${name} redémarrée`,
	stop: (name) => `app de ${name} arrêtée`,
	'stop-all': (name) => `${name} arrêtée, services compris`,
};

const SERVICES_SUCCESS_TEXTS: Record<ActionId, Sentence> = {
	...SUCCESS_TEXTS,
	start: (name) => `Services de ${name} démarrés`,
	'stop-all': (name) => `Services de ${name} arrêtés`,
};

const FAILURE_TEXTS: Record<ActionId, Sentence> = {
	start: (name) => `Le démarrage de ${name} a échoué`,
	restart: (name) => `Le redémarrage de ${name} a échoué`,
	stop: (name) => `L'arrêt de l'app de ${name} a échoué`,
	'stop-all': (name) => `L'arrêt complet de ${name} a échoué`,
};

const ERROR_TEXTS = new Map<unknown, Sentence>([
	['outdated', () => 'devslot a été mis à jour : ds ui stop && ds ui start'],
	[
		'no_systemd',
		(name) => `systemd est injoignable : rien n'a été fait sur ${name}`,
	],
	['unknown_instance', (name) => `${name} n'existe plus`],
	['busy', () => 'Le serveur est occupé : réessayez dans un instant'],
	['app_failed', (name) => `L'app de ${name} n'a pas démarré`],
]);

/** The sentence of an error code of the server, `null` for one it has none for. */
export function errorTextOf(error: unknown, name: string): string | null {
	return ERROR_TEXTS.get(error)?.(name) ?? null;
}

/**
 * What an answer to an action means. A lost connection is "unknown", never a
 * failure: the action goes on in its own unit.
 */
export function outcomeOf(
	actionId: ActionId,
	name: string,
	{ status, body }: Answer,
	target: ActionTarget = 'app'
): Outcome {
	if (body === null || typeof body !== 'object') {
		const message = `Résultat inconnu pour ${name}`;
		return { kind: 'unknown', message, hint: 'Relecture en cours', output: '' };
	}
	const { ok, error, output: rawOutput } = body as ActionBody;
	const output = typeof rawOutput === 'string' ? rawOutput : '';
	if (status === 200 && ok === true) {
		const texts = target === 'app' ? SUCCESS_TEXTS : SERVICES_SUCCESS_TEXTS;
		return { kind: 'success', message: texts[actionId](name), output };
	}
	if (status === 409 && error === 'instance_busy') {
		const message = `Une action est déjà en cours sur ${name}`;
		return { kind: 'busy', message, output: '' };
	}
	const message = errorTextOf(error, name) ?? FAILURE_TEXTS[actionId](name);
	return { kind: 'failure', message, output };
}

/** The line a failure is summed up with: the last one the command wrote. */
export function lastLineOf(output: string): string {
	return output.trimEnd().split('\n').at(-1) ?? '';
}
