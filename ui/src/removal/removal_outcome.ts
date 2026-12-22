/** What the answer to a removal means. */

import { t } from '@lingui/core/macro';

import { type Outcome, errorTextOf } from '#actions/outcome.ts';
import type { Answer } from '#api.ts';
import { sortedBlockers } from '#removal/preview.ts';
import { type Blocker, blockerSentence } from '#removal/sentences.ts';

export type RemovalOutcome = Outcome & {
	removal:
		| { kind: 'removed' | 'changed' | 'busy' | 'unknown' | 'failed' }
		| { kind: 'refused'; blockers: Blocker[] };
};

/** A leftover is a folder git does not know: it has no branch to report. */
export type RemovedFolder = { hasBranch: boolean };

type RemovalResult = {
	outcome?: unknown;
	code?: unknown;
	branch?: unknown;
	message?: unknown;
	warnings?: unknown;
	blockers?: unknown;
};

type RemovalBody = {
	ok?: unknown;
	error?: unknown;
	output?: unknown;
	result?: RemovalResult | null;
};

function textOf(value: unknown): string {
	return typeof value === 'string' ? value : '';
}

function errorMessage(name: string, error: unknown): string | null {
	if (error === 'no_systemd') {
		return t`systemd is unreachable: nothing of ${name} was removed`;
	}
	return errorTextOf(error, name);
}

function removedMessage(
	name: string,
	{ branch }: RemovalResult,
	{ hasBranch }: Readonly<RemovedFolder>
): string {
	if (!hasBranch) return t`${name} removed`;
	const fate = branch === 'deleted' ? t`branch deleted` : t`branch kept`;
	return t`${name} removed, ${fate}`;
}

function removedOutcome(
	name: string,
	result: RemovalResult,
	folder: Readonly<RemovedFolder>
): RemovalOutcome {
	const warnings = Array.isArray(result.warnings) ? result.warnings : [];
	return {
		kind: 'success',
		message: removedMessage(name, result, folder),
		output: warnings
			.filter((warning) => typeof warning === 'string')
			.join('\n'),
		removal: { kind: 'removed' },
	};
}

function refusedOutcome(
	name: string,
	result: RemovalResult,
	output: string
): RemovalOutcome {
	if (result.code === 'changed') {
		return {
			kind: 'busy',
			message: t`${name} changed since the preview: nothing was removed`,
			output: '',
			removal: { kind: 'changed' },
		};
	}
	const listed = sortedBlockers(result.blockers);
	const blockers = listed.length > 0 ? listed : [{ code: result.code }];
	return {
		kind: 'failure',
		message: t`devslot refused to remove ${name}: nothing was removed`,
		output: [output, ...blockers.map(blockerSentence)]
			.filter((line) => line !== '')
			.join('\n'),
		removal: { kind: 'refused', blockers },
	};
}

function lostOutcome(name: string): RemovalOutcome {
	return {
		kind: 'unknown',
		message: t`Unknown result for ${name}`,
		hint: t`The removal may still be running. Reading again`,
		output: '',
		removal: { kind: 'unknown' },
	};
}

function busyOutcome(name: string): RemovalOutcome {
	return {
		kind: 'busy',
		message: t`An action is already running on ${name}`,
		output: '',
		removal: { kind: 'busy' },
	};
}

function failedOutcome(
	name: string,
	{ status }: Answer,
	{ error, result, output }: RemovalBody
): RemovalOutcome {
	const known = errorMessage(name, status === 429 ? 'busy' : error);
	const fallback = textOf(result?.message) || t`Removing ${name} failed`;
	return {
		kind: 'failure',
		message: known ?? fallback,
		output: textOf(output),
		removal: { kind: 'failed' },
	};
}

/**
 * A lost answer is "unknown", never a failure: the removal goes on in its own
 * unit.
 */
export function removalOutcomeOf(
	name: string,
	answer: Readonly<Answer>,
	folder: Readonly<RemovedFolder> = { hasBranch: true }
): RemovalOutcome {
	const { status, body } = answer;
	if (body === null || typeof body !== 'object') return lostOutcome(name);
	const content: RemovalBody = body;
	const { ok, error, result } = content;
	const isRemoved = status === 200 && ok === true;
	if (isRemoved && result?.outcome === 'removed') {
		return removedOutcome(name, result, folder);
	}
	if (status === 409 && error === 'instance_busy') return busyOutcome(name);
	if (result?.outcome === 'refused') {
		return refusedOutcome(name, result, textOf(content.output));
	}
	return failedOutcome(name, answer, content);
}
