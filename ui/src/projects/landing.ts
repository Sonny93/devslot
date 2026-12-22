/** The words of the `land:` line, as `docs/worktrees.md` defines them, in text. */

import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, t } from '@lingui/core/macro';

const WORD_WITH_REASON = /^([a-z-]+)(?:\(([a-z-]+)\))?$/;
/** `not-needed`: the remote already had it. */
const PUSHED_WORDS: readonly string[] = ['pushed', 'not-needed'];

const REASONS: Record<string, MessageDescriptor> = {
	'non-fast-forward': msg`the remote base has moved on`,
	rejected: msg`refused by the remote`,
	auth: msg`authentication`,
	network: msg`network`,
	timeout: msg`out of time`,
	'ambiguous-remote': msg`several remotes`,
	lease: msg`the remote branch moved`,
	'not-merged': msg`commits outside the base`,
	'in-use': msg`used by another branch`,
	'not-named-like-worktree': msg`not named like the worktree`,
	disabled: msg`pushing is off`,
	'no-remote': msg`no remote`,
};

type Outcome = { word: string; reason: string | undefined };

function outcomeOf(text: string): Outcome {
	const [, word = text, reason] = WORD_WITH_REASON.exec(text) ?? [];
	return { word, reason };
}

function withReason(text: string, reason: string | undefined): string {
	if (reason === undefined) return text;
	const known = REASONS[reason];
	return `${text} (${known ? i18n._(known) : reason})`;
}

export function isPushed(base: string): boolean {
	return PUSHED_WORDS.includes(outcomeOf(base).word);
}

export function baseText(base: string): string {
	if (isPushed(base)) return t`pushed`;
	const { word, reason } = outcomeOf(base);
	const cause = word === 'not-pushed' ? reason : word;
	return withReason(t`not pushed`, cause);
}

/** What happened to the remote branch, empty when it says nothing. */
export function remoteBranchText(remoteBranch: string): string {
	const { word, reason } = outcomeOf(remoteBranch);
	if (word === 'deleted') return t`remote branch deleted`;
	return word === 'kept' ? withReason(t`remote branch kept`, reason) : '';
}

/** The day and month, in UTC: the listing gives a date without a time. */
export function landingDateText(date: string): string {
	if (Number.isNaN(Date.parse(date))) return date;
	return new Intl.DateTimeFormat(i18n.locale, {
		day: 'numeric',
		month: 'short',
		timeZone: 'UTC',
	}).format(new Date(date));
}
