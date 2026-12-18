import { t } from '@lingui/core/macro';

import type { Answer } from '#api.ts';
import type { Snapshot } from '#instances/types.ts';

const KNOWN_UI_VERSION = 1;

export type Failure =
	| { kind: 'unreachable' | 'outdated' | 'newer_version' }
	| { kind: 'listing_failed'; output: string };

/** The last state read, and why the latest read did not replace it. */
export type Reading = {
	snapshot: Snapshot | null;
	failure: Failure | null;
	failingSince: number | null;
};

type Body = {
	ok?: unknown;
	error?: unknown;
	output?: unknown;
	result?: unknown;
};

function isObject(value: unknown): value is object {
	return value !== null && typeof value === 'object';
}

/** What a failed read means for the page: `null` when the answer is usable. */
export function classifyAnswer({ status, body }: Answer): Failure | null {
	if (!isObject(body)) {
		return { kind: 'unreachable' };
	}
	const { ok, error, output, result } = body as Body;
	if (status === 503 && error === 'listing_failed') {
		return {
			kind: 'listing_failed',
			output: typeof output === 'string' ? output : '',
		};
	}
	if (status === 503 && error === 'outdated') {
		return { kind: 'outdated' };
	}
	if (status !== 200 || ok !== true || !isObject(result)) {
		return { kind: 'unreachable' };
	}
	if (Number((result as Snapshot).ui_version) > KNOWN_UI_VERSION) {
		return { kind: 'newer_version' };
	}
	return null;
}

export function nextReading(
	previous: Reading | undefined,
	answer: Answer,
	now: number
): Reading {
	const failure = classifyAnswer(answer);
	if (failure === null) {
		const snapshot = (answer.body as { result: Snapshot }).result;
		return { snapshot, failure: null, failingSince: null };
	}
	return {
		snapshot: previous?.snapshot ?? null,
		failure,
		failingSince: previous?.failingSince ?? now,
	};
}

export function bannerMessage(failure: Failure, lastReadClock: string): string {
	const since = lastReadClock
		? ` ${t`Last successful read at ${lastReadClock}.`}`
		: '';
	switch (failure.kind) {
		case 'listing_failed':
			return `${t`ds ls failed.`}${since}`;
		case 'outdated':
			return `${t`devslot was updated: ds ui stop && ds ui start.`}${since}`;
		case 'newer_version':
			return `${t`This page is older than the server: reload the page.`}${since}`;
		case 'unreachable':
			return `${t`The devslot interface no longer answers.`}${since}`;
	}
}
