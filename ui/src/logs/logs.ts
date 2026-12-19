import { t } from '@lingui/core/macro';

import { isOutOfDevslot } from '#actions/availability.ts';
import type { Answer } from '#api.ts';
import { isFolderMissing } from '#instances/instances.ts';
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
const ERROR_TEXTS = new Map<unknown, (name: string) => string>([
	['outdated', () => t`devslot was updated: ds ui stop && ds ui start`],
	['unknown_instance', (name) => t`${name} no longer exists`],
	['busy', () => t`The server is busy: try again with “Read again”`],
]);

export function logAvailabilityOf(instance: Instance): LogAvailability {
	if (isFolderMissing(instance)) {
		return 'none';
	}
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
	return {
		kind: 'error',
		message:
			describe?.(name) ??
			t`The log could not be read: try again with “Read again”`,
	};
}
