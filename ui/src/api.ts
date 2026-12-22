/** The only module of the interface that talks to the server (a lint rule checks it). */

import { checkoutIdOf } from '#removal/removal_subject.ts';

export type Answer = {
	status: number;
	body: unknown;
};

const STATE_TIMEOUT_MS = 10_000;
const ACTION_TIMEOUT_MS = 12 * 60 * 1000;
const LOG_TIMEOUT_MS = 35_000;
/** The server stops a preview after 100 s: the page waits a little longer. */
const PREVIEW_TIMEOUT_MS = 105_000;

/** A request the network refused answers with status 0 and no body. */
async function send(path: string, options: RequestInit): Promise<Answer> {
	try {
		const response = await fetch(path, {
			...options,
			headers: { 'X-Devslot-UI': '1' },
			cache: 'no-store',
		});
		const body: unknown = await response.json().catch(() => null);
		return { status: response.status, body };
	} catch {
		return { status: 0, body: null };
	}
}

/** `key` is an instance name, or names a folder that has no instance. */
function targetPath(key: string, route: string): string {
	const id = checkoutIdOf(key);
	return id === null
		? `/api/instances/${encodeURIComponent(key)}/${route}`
		: `/api/checkouts/${encodeURIComponent(id)}/${route}`;
}

export function fetchState(signal: AbortSignal): Promise<Answer> {
	return send('/api/state', {
		signal: AbortSignal.any([signal, AbortSignal.timeout(STATE_TIMEOUT_MS)]),
	});
}

export function postAction(key: string, route: string): Promise<Answer> {
	return send(targetPath(key, route), {
		method: 'POST',
		signal: AbortSignal.timeout(ACTION_TIMEOUT_MS),
	});
}

export function fetchLogs(name: string, signal: AbortSignal): Promise<Answer> {
	return send(targetPath(name, 'logs'), {
		signal: AbortSignal.any([signal, AbortSignal.timeout(LOG_TIMEOUT_MS)]),
	});
}

export function fetchRemovalPreview(
	key: string,
	signal: AbortSignal
): Promise<Answer> {
	return send(targetPath(key, 'removal'), {
		signal: AbortSignal.any([signal, AbortSignal.timeout(PREVIEW_TIMEOUT_MS)]),
	});
}

/** The digest ties the removal to the preview the user read: never forced. */
export function postRemoval(key: string, digest: string): Promise<Answer> {
	return postAction(key, `remove/${encodeURIComponent(digest)}`);
}
