/** The repositories of the machine and their folders, as `ds ls --json` lists them. */

export type CheckoutKind = 'worktree' | 'clone' | 'leftover' | 'broken_link';

export type Checkout = {
	id: string;
	kind: CheckoutKind;
	path: string;
	branch: string | null;
	instance: string | null;
	/** For a broken link: whether a repair may be proposed. */
	is_repairable?: boolean;
	/** For a leftover: whether it holds no file, only folders. */
	is_empty?: boolean;
	/** The worktree whose record a repair would take. */
	record_owner?: string;
};

export type Landing = {
	date: string;
	branch: string;
	target: string;
	/** The words of the `land:` line, such as `not-pushed(network)`. */
	base: string;
	remote_branch: string;
};

export type Project = {
	name: string;
	path: string;
	/** `null`: devslot has nothing to run in this repository. */
	state: 'ready' | 'to_configure' | null;
	/** Another project has the same name. */
	is_ambiguous: boolean;
	last_landing: Landing | null;
	checkouts: Checkout[];
};
