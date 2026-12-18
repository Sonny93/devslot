import {
	MutationObserver,
	QueryClient,
	QueryObserver,
} from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import {
	type RecordedOutcome,
	instanceActionOptions,
} from '#actions/action_options.ts';
import { type Answer, fetchState, postAction } from '#api.ts';
import { STATE_KEY, stateQueryOptions } from '#state/state_query.ts';

vi.mock('#api.ts', () => ({
	fetchState: vi.fn<typeof fetchState>(),
	postAction: vi.fn<typeof postAction>(),
}));

const DONE: Answer = { status: 200, body: { ok: true } };

function stateReadAt(readAt: string): Answer {
	return {
		status: 200,
		body: { ok: true, result: { ui_version: 1, read_at: readAt } },
	};
}

async function watchState() {
	const client = new QueryClient();
	new QueryObserver(client, stateQueryOptions).subscribe(() => {});
	await vi.waitFor(() => expect(readAtOf(client)).toBe('first'));
	return client;
}

function readAtOf(client: QueryClient) {
	return client.getQueryData(stateQueryOptions.queryKey)?.snapshot?.read_at;
}

/** An answer the server gives only when the test says so. */
function deferredAnswer() {
	let settle: (answer: Answer) => void = () => {};
	const promise = new Promise<Answer>((resolve) => {
		settle = resolve;
	});
	return { promise, resolve: settle };
}

function startSlowRead(client: QueryClient) {
	const read = deferredAnswer();
	vi.mocked(fetchState).mockReturnValueOnce(read.promise);
	void client.refetchQueries({ queryKey: STATE_KEY });
	return read;
}

function runStop(client: QueryClient) {
	const options = instanceActionOptions(client, 'web-shop', () => {});
	return new MutationObserver(client, options).mutate('stop');
}

beforeEach(() => {
	vi.mocked(fetchState)
		.mockReset()
		.mockResolvedValue(stateReadAt('after'))
		.mockResolvedValueOnce(stateReadAt('first'));
	vi.mocked(postAction).mockReset().mockResolvedValue(DONE);
});

describe('instanceActionOptions', () => {
	it('should ignore a read started before the action that ends during it', async () => {
		const client = await watchState();
		const oldRead = startSlowRead(client);
		const action = deferredAnswer();
		vi.mocked(postAction).mockReturnValueOnce(action.promise);
		const done = runStop(client);
		await vi.waitFor(() => expect(postAction).toHaveBeenCalled());

		oldRead.resolve(stateReadAt('stale'));
		await oldRead.promise;

		expect(readAtOf(client)).toBe('first');
		action.resolve(DONE);
		await done;
		expect(readAtOf(client)).toBe('after');
	});

	it('should ignore a read started during the action that ends after it', async () => {
		const client = await watchState();
		const action = deferredAnswer();
		vi.mocked(postAction).mockReturnValueOnce(action.promise);
		const done = runStop(client);
		await vi.waitFor(() => expect(postAction).toHaveBeenCalled());
		const lateRead = startSlowRead(client);

		action.resolve(DONE);
		await done;
		lateRead.resolve(stateReadAt('stale'));
		await lateRead.promise;

		expect(readAtOf(client)).toBe('after');
	});

	it('should stay pending until a read ends when another action cancels its own', async () => {
		const client = await watchState();
		const cancelledRead = deferredAnswer();
		const nextRead = deferredAnswer();
		vi.mocked(fetchState)
			.mockReturnValueOnce(cancelledRead.promise)
			.mockReturnValueOnce(nextRead.promise);
		let isDone = false;
		const done = runStop(client).then(() => (isDone = true));
		await vi.waitFor(() => expect(fetchState).toHaveBeenCalledTimes(2));
		vi.mocked(postAction).mockReturnValueOnce(deferredAnswer().promise);
		const other = instanceActionOptions(client, 'blog', () => {});

		void new MutationObserver(client, other).mutate('stop');

		await vi.waitFor(() => expect(fetchState).toHaveBeenCalledTimes(3));
		expect(isDone).toBe(false);
		nextRead.resolve(stateReadAt('after'));
		await done;
		expect(readAtOf(client)).toBe('after');
	});

	it('should keep only the last outcome of the instance', async () => {
		const client = await watchState();
		await runStop(client);
		vi.mocked(postAction).mockResolvedValue({ status: 0, body: null });

		await runStop(client);

		const kept = client
			.getMutationCache()
			.findAll({ mutationKey: ['action'] })
			.map((mutation) => mutation.state.data as RecordedOutcome);
		expect(kept.map((recorded) => recorded.outcomeNow())).toEqual([
			expect.objectContaining({ kind: 'unknown' }),
		]);
	});
});
