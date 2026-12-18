import { vi } from 'vitest';

import type { fetchLogs, fetchState, postAction } from '#api.ts';

/** The server calls of `#api.ts`, answered by the test. */
export function apiMock() {
	return {
		fetchState: vi.fn<typeof fetchState>(),
		fetchLogs: vi.fn<typeof fetchLogs>(),
		postAction: vi.fn<typeof postAction>(),
	};
}
