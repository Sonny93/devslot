const STATE_PATH = '/api/state';

export async function fetchState(signal: AbortSignal): Promise<unknown> {
	const response = await fetch(STATE_PATH, {
		headers: { 'X-Devslot-UI': '1' },
		cache: 'no-store',
		signal,
	});
	return response.json();
}
