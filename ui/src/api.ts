/** The only module of the interface that talks to the server (a lint rule checks it). */

export type Answer = {
	status: number;
	body: unknown;
};

const STATE_TIMEOUT_MS = 10_000;
const ACTION_TIMEOUT_MS = 12 * 60 * 1000;
const LOG_TIMEOUT_MS = 35_000;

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

function instancePath(name: string, route: string): string {
	return `/api/instances/${encodeURIComponent(name)}/${route}`;
}

export function fetchState(signal: AbortSignal): Promise<Answer> {
	return send('/api/state', {
		signal: AbortSignal.any([signal, AbortSignal.timeout(STATE_TIMEOUT_MS)]),
	});
}

export function postAction(name: string, route: string): Promise<Answer> {
	return send(instancePath(name, route), {
		method: 'POST',
		signal: AbortSignal.timeout(ACTION_TIMEOUT_MS),
	});
}

export function fetchLogs(name: string, signal: AbortSignal): Promise<Answer> {
	return send(instancePath(name, 'logs'), {
		signal: AbortSignal.any([signal, AbortSignal.timeout(LOG_TIMEOUT_MS)]),
	});
}
