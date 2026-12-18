import type { Instance } from '#instances/types.ts';

/** A linked worktree whose app runs, for the tests. */
export function buildInstance(overrides: Partial<Instance> = {}): Instance {
	return {
		name: 'app-feature',
		project: 'app',
		path: '/work/app-feature',
		worktree: true,
		branch: 'feat/search',
		app: { state: 'running', since: null },
		sessions: [],
		other_listeners: [],
		ports: [{ var: 'PORT', port: 20100, kind: 'web' }],
		last_activity: null,
		description: null,
		ticket: null,
		app_url: 'http://app-feature.localhost:20100',
		...overrides,
	};
}
