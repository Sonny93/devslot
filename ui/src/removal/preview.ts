/** What the removal window reads in a preview. */

import { t } from '@lingui/core/macro';

import { errorTextOf } from '#actions/outcome.ts';
import type { Answer } from '#api.ts';
import type { Blocker, Kept, ReportedProcess } from '#removal/sentences.ts';

const DIGEST_PATTERN = /^[0-9a-f]{16}$/;

export type Remains = {
	containers: string[];
	volumes: string[];
	app: 'running' | 'stopped' | 'failed' | null;
};

export type Preview = {
	path?: string;
	folder?: 'present' | 'missing';
	instance?: string | null;
	remains?: Remains;
	empty_folders?: number;
	shared_databases?: { server: string; database: string }[];
	branch?: { name?: string; will_be_deleted?: boolean } | null;
	removable: boolean;
	blockers: Blocker[];
	digest?: string;
	will_stop?: ReportedProcess[];
	left_running?: ReportedProcess[];
	deletes_ignored_files?: boolean;
	kept?: Kept | null;
};

export type PreviewOutcome =
	| { kind: 'ready'; preview: Preview }
	| { kind: 'error'; message: string; output: string };

type PreviewBody = { ok?: unknown; error?: unknown; output?: unknown } & {
	result?: unknown;
};

function isBlocker(value: unknown): value is Blocker {
	return value !== null && typeof value === 'object';
}

/** The blockers in the order to read them: `unexamined` first. */
export function sortedBlockers(blockers: unknown): Blocker[] {
	const list = Array.isArray(blockers) ? blockers.filter(isBlocker) : [];
	return [
		...list.filter((blocker) => blocker.code === 'unexamined'),
		...list.filter((blocker) => blocker.code !== 'unexamined'),
	];
}

export function canRemove(preview: Readonly<Preview>): boolean {
	return (
		preview.removable &&
		preview.blockers.length === 0 &&
		DIGEST_PATTERN.test(preview.digest ?? '')
	);
}

function isPreview(result: unknown): result is Preview {
	if (result === null || typeof result !== 'object') return false;
	return (
		'removable' in result &&
		typeof result.removable === 'boolean' &&
		'blockers' in result &&
		Array.isArray(result.blockers)
	);
}

function previewError(name: string, status: number, body: PreviewBody) {
	const error = status === 429 ? 'busy' : body.error;
	return {
		kind: 'error',
		message:
			errorTextOf(error, name) ??
			t`The preview could not be read: devslot cannot tell what would be lost`,
		output: typeof body.output === 'string' ? body.output : '',
	} satisfies PreviewOutcome;
}

export function previewOutcomeOf(
	name: string,
	{ status, body }: Readonly<Answer>
): PreviewOutcome {
	const content: PreviewBody =
		body !== null && typeof body === 'object' ? body : {};
	const { ok, result } = content;
	if (status === 200 && ok === true && isPreview(result)) {
		const blockers = sortedBlockers(result.blockers);
		return { kind: 'ready', preview: { ...result, blockers } };
	}
	return previewError(name, status, content);
}
