/** The only module of the interface that talks to the server (a lint rule checks it). */

export type Answer = {
	status: number;
	body: unknown;
};

const REQUEST_TIMEOUT_MS = 10_000;

/** A request the network refused answers with status 0 and no body. */
export async function fetchState(signal: AbortSignal): Promise<Answer> {
	try {
		const response = await fetch('/api/state', {
			headers: { 'X-Devslot-UI': '1' },
			cache: 'no-store',
			signal: AbortSignal.any([
				signal,
				AbortSignal.timeout(REQUEST_TIMEOUT_MS),
			]),
		});
		const body: unknown = await response.json().catch(() => null);
		return { status: response.status, body };
	} catch {
		return { status: 0, body: null };
	}
}
