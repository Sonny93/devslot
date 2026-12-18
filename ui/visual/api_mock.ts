import { vi } from 'vitest';

import type {
	fetchLogs,
	fetchRemovalPreview,
	fetchState,
	postAction,
	postRemoval,
} from '#api.ts';

/** The server calls of `#api.ts`, answered by the test. */
export function apiMock() {
	return {
		fetchState: vi.fn<typeof fetchState>(),
		fetchLogs: vi.fn<typeof fetchLogs>(),
		fetchRemovalPreview: vi.fn<typeof fetchRemovalPreview>(),
		postAction: vi.fn<typeof postAction>(),
		postRemoval: vi.fn<typeof postRemoval>(),
	};
}
