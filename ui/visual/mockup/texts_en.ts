import type { Texts } from '#ui/visual/mockup/texts_fr.ts';

export const english: Texts = {
	locale: 'en',
	ready: 'ready',
	toConfigure: 'to configure',
	otherRepositories: {
		one: '# other repository',
		other: '# other repositories',
	},
	partialList:
		'Partial list: too many folders to walk, some repositories may be missing.',
	lastLanding: 'Last landing:',
	towards: 'to',
	pushed: 'pushed',
	notPushed: 'not pushed',
	landedOn: 'on',
	remoteDeleted: 'remote branch deleted',
	remoteKept: 'remote branch kept',
	reasons: {
		'non-fast-forward': 'the remote base has moved on',
		network: 'network',
	},
	twins: (name) => `Two repositories are named ${name}. This one:`,
	kinds: {
		worktree: 'unregistered',
		clone: 'clone',
		leftover: 'leftover',
		broken_link: 'broken link',
	},
	otherFolders: { one: '# other folder', other: '# other folders' },
	folderKinds: {
		worktree: {
			one: '# unregistered worktree',
			other: '# unregistered worktrees',
		},
		clone: { one: '# clone', other: '# clones' },
		leftover: { one: '# leftover', other: '# leftovers' },
		broken_link: { one: '# broken link', other: '# broken links' },
	},
	colon: ':',
	clonesListed: 'Listed only: devslot does not manage clones.',
	emptyLeftover: 'No file, only empty folders.',
	removeLeftover: 'Remove…',
	leftoverWithFiles:
		'This folder holds files that git cannot check. This command lists them, then asks for confirmation:',
	brokenLink:
		'The repository of this worktree cannot be found: moved, deleted, or its disk is missing. It may hold work in progress. If it was moved, run this from its new location:',
	commandSubject: (name) => `the command for ${name}`,
	noWorktree: 'No worktree for this project.',
	notConfigured: 'devslot is not configured here yet. In a terminal:',
	initHelp:
		'ds init suggests the configuration, ds doctor says what is missing.',
	leftoverTitle: (name) => `Remove the leftover ${name}?`,
	leftoverProject: (project, machine) => `Project ${project} on ${machine}`,
	labels: {
		ok: 'OK',
		folder: 'Folder',
		database: 'Database',
		kept: 'Kept',
		blocked: 'Blocks',
	},
	noFile: 'No file in the folder',
	noSession: 'No Claude Code session inside',
	noProcess: 'No process inside',
	emptyFolders: {
		one: '# empty folder removed',
		other: '# empty folders removed',
	},
	databaseRemoved: (database) =>
		`${database} on the shared postgres: removed with it`,
	keptRest: 'The git branches and everything else',
	nothingToLoseFolder:
		'Nothing to lose, as far as devslot knows. Ignored files (.env, local databases) go with the folder.',
	onlyListed: 'Only what is listed above is removed.',
	rootOwned: 'These folders belong to root: devslot cannot remove them.',
	takeBack: 'Take the folder back in a terminal, then come back:',
	cancel: 'Cancel',
	close: 'Close',
	remove: 'Remove',
	removing: 'Removing…',
	removed: (name) => `${name} removed`,
	mockup: 'Mockup',
	darkTheme: 'Dark',
	partialSwitch: 'Partial list',
};
