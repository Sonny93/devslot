import { t } from '@lingui/core/macro';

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
	start: (name) => t`${name} running`,
	restart: (name) => t`App of ${name} restarted`,
	stop: (name) => t`App of ${name} stopped`,
	'stop-all': (name) => t`${name} stopped, services included`,
};

const SERVICES_SUCCESS_TEXTS: Record<ActionId, Sentence> = {
	...SUCCESS_TEXTS,
	start: (name) => t`Services of ${name} started`,
	'stop-all': (name) => t`Services of ${name} stopped`,
};

const FAILURE_TEXTS: Record<ActionId, Sentence> = {
	start: (name) => t`Starting ${name} failed`,
	restart: (name) => t`Restarting ${name} failed`,
	stop: (name) => t`Stopping the app of ${name} failed`,
	'stop-all': (name) => t`Stopping everything of ${name} failed`,
};

const ERROR_TEXTS = new Map<unknown, Sentence>([
	['outdated', () => t`devslot was updated: ds ui stop && ds ui start`],
	[
		'no_systemd',
		(name) => t`systemd is unreachable: nothing was done on ${name}`,
	],
	['unknown_instance', (name) => t`${name} no longer exists`],
	['busy', () => t`The server is busy: try again in a moment`],
	['app_failed', (name) => t`The app of ${name} did not start`],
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
		const message = t`Unknown result for ${name}`;
		return { kind: 'unknown', message, hint: t`Reading again`, output: '' };
	}
	const { ok, error, output: rawOutput } = body as ActionBody;
	const output = typeof rawOutput === 'string' ? rawOutput : '';
	if (status === 200 && ok === true) {
		const texts = target === 'app' ? SUCCESS_TEXTS : SERVICES_SUCCESS_TEXTS;
		return { kind: 'success', message: texts[actionId](name), output };
	}
	if (status === 409 && error === 'instance_busy') {
		const message = t`An action is already running on ${name}`;
		return { kind: 'busy', message, output: '' };
	}
	const message = errorTextOf(error, name) ?? FAILURE_TEXTS[actionId](name);
	return { kind: 'failure', message, output };
}

/** The line a failure is summed up with: the last one the command wrote. */
export function lastLineOf(output: string): string {
	return output.trimEnd().split('\n').at(-1) ?? '';
}
