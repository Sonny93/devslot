import { isOutOfDevslot } from '#actions/availability.ts';
import type { Answer } from '#api.ts';
import type { Instance } from '#instances/types.ts';

export type LogAvailability = 'none' | 'out_of_devslot' | 'readable';

export type LogOutcome =
	| { kind: 'ready'; lines: string[] }
	| { kind: 'error'; message: string };

type LogBody = {
	ok?: unknown;
	error?: unknown;
	result?: { lines?: unknown } | null;
};

const BUSY_STATUS = 429;
const UNREADABLE_TEXT =
	"Le journal n'a pas pu être lu : réessayez avec « Relire »";

const ERROR_TEXTS = new Map<unknown, (name: string) => string>([
	['outdated', () => 'devslot a été mis à jour : ds ui stop && ds ui start'],
	['unknown_instance', (name) => `${name} n'existe plus`],
	['busy', () => 'Le serveur est occupé : réessayez avec « Relire »'],
]);

export function logAvailabilityOf(instance: Instance): LogAvailability {
	if (instance.app === undefined) {
		return 'none';
	}
	return isOutOfDevslot(instance) ? 'out_of_devslot' : 'readable';
}

/** The text "Copier" puts in the clipboard: the cleaned lines. */
export function logTextOf(lines: readonly string[]): string {
	return lines.join('\n');
}

export function lineToneOf(line: string): 'bad' | 'warn' | null {
	if (line.includes('[error]') || line.includes('[fatal]')) {
		return 'bad';
	}
	return line.includes('[warn]') ? 'warn' : null;
}

function linesOf(body: LogBody | null): string[] | null {
	const lines = body?.result?.lines;
	const isText =
		Array.isArray(lines) && lines.every((line) => typeof line === 'string');
	return isText ? lines : null;
}

/** A lost connection is an error, never an empty journal. */
export function logOutcomeOf(
	name: string,
	{ status, body }: Answer
): LogOutcome {
	const answer = body as LogBody | null;
	const lines = linesOf(answer);
	if (status === 200 && answer?.ok === true && lines) {
		return { kind: 'ready', lines };
	}
	const error = status === BUSY_STATUS ? 'busy' : answer?.error;
	const describe = ERROR_TEXTS.get(error);
	return { kind: 'error', message: describe?.(name) ?? UNREADABLE_TEXT };
}
