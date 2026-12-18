import { afterEach, describe, expect, it, vi } from 'vitest';

import { fetchLogs, postAction } from '#api.ts';

afterEach(() => {
	vi.unstubAllGlobals();
});

function answerWith(body: string) {
	const request = vi
		.fn<typeof window.fetch>()
		.mockResolvedValue(new Response(body));
	vi.stubGlobal('fetch', request);
	return request;
}

describe('postAction', () => {
	it('should post to the encoded path of the instance with the header', async () => {
		const request = answerWith('{"ok":true}');

		const answer = await postAction('a b', 'stop-all');

		expect(answer).toEqual({ status: 200, body: { ok: true } });
		expect(request).toHaveBeenCalledWith(
			'/api/instances/a%20b/stop-all',
			expect.objectContaining({
				method: 'POST',
				headers: { 'X-Devslot-UI': '1' },
			})
		);
	});

	it('should answer with status 0 when the connection is lost', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn<typeof window.fetch>().mockRejectedValue(new TypeError('network'))
		);

		const answer = await postAction('web-shop', 'start');

		expect(answer).toEqual({ status: 0, body: null });
	});
});

describe('fetchLogs', () => {
	it('should read the journal of the instance', async () => {
		const request = answerWith('not json');

		const answer = await fetchLogs('web-shop', new AbortController().signal);

		expect(answer).toEqual({ status: 200, body: null });
		expect(request).toHaveBeenCalledWith(
			'/api/instances/web-shop/logs',
			expect.objectContaining({ cache: 'no-store' })
		);
	});
});
