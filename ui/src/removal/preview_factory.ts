import type { Preview } from '#removal/preview.ts';

/** A preview nothing blocks, for the tests. */
export function buildPreview(
	overrides: Readonly<Partial<Preview>> = {}
): Preview {
	return {
		path: '/home/me/dev/.worktrees/app/feat',
		branch: { name: 'feat', will_be_deleted: true },
		removable: true,
		blockers: [],
		digest: '9f2c4a1b7e3d0c55',
		will_stop: [],
		left_running: [],
		deletes_ignored_files: true,
		kept: null,
		...overrides,
	};
}
