import { afterEach, describe, expect, it, vi } from 'vitest';

import {
	fetchLogs,
	fetchRemovalPreview,
	postAction,
	postRemoval,
} from '#api.ts';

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

describe('postRemoval', () => {
	it('should address a folder without instance by its identifier', async () => {
		const request = answerWith('{"ok":true}');

		await postRemoval('checkout.0123456789abcdef', 'fedcba9876543210');

		expect(request).toHaveBeenCalledWith(
			'/api/checkouts/0123456789abcdef/remove/fedcba9876543210',
			expect.objectContaining({ method: 'POST' })
		);
	});

	it('should send nothing but the encoded name and digest', async () => {
		const request = answerWith('{"ok":true}');

		await postRemoval('a b', '../x');

		expect(request).toHaveBeenCalledWith(
			'/api/instances/a%20b/remove/..%2Fx',
			expect.objectContaining({ method: 'POST' })
		);
		expect(request.mock.calls[0]?.[1]).not.toHaveProperty('body');
	});
});

describe('fetchRemovalPreview', () => {
	it('should read the removal route of the instance', async () => {
		const request = answerWith('{"ok":true}');

		await fetchRemovalPreview('a b', new AbortController().signal);

		expect(request).toHaveBeenCalledWith(
			'/api/instances/a%20b/removal',
			expect.objectContaining({ cache: 'no-store' })
		);
	});
});
