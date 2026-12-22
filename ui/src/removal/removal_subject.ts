/**
 * What a removal window is about: an instance, or a folder of a project that
 * has none.
 */

import { projectLabel, projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { folderNameOf } from '#projects/inventory.ts';
import type { Checkout, Project } from '#projects/types.ts';
import {
	type SharedDatabases,
	sharedDatabasesOf,
} from '#removal/check_rows.ts';

/** An instance name holds no dot: it never meets a folder asked by identifier. */
const CHECKOUT_KEY_PREFIX = 'checkout.';

export type RemovalSubject = {
	/** What the server is asked about, and what its actions are recorded under. */
	key: string;
	name: string;
	kind: 'instance' | 'worktree' | 'leftover';
	projectName: string;
	branch: string | null;
	path: string;
	databases: SharedDatabases[];
};

export function subjectOfInstance(
	instance: Readonly<Instance>
): RemovalSubject {
	return {
		key: instance.name,
		name: instance.name,
		kind: instance.worktree === true ? 'worktree' : 'instance',
		projectName: projectLabel(projectOf(instance)),
		branch: instance.branch ?? null,
		path: instance.path,
		databases: sharedDatabasesOf(instance),
	};
}

function checkoutKeyOf({ id }: Readonly<Checkout>): string {
	return `${CHECKOUT_KEY_PREFIX}${id}`;
}

export function subjectOfCheckout(
	checkout: Readonly<Checkout>,
	project: Readonly<Project>
): RemovalSubject {
	return {
		key: checkoutKeyOf(checkout),
		name: folderNameOf(checkout.path),
		kind: checkout.kind === 'leftover' ? 'leftover' : 'worktree',
		projectName: projectLabel(project.name),
		branch: checkout.branch,
		path: checkout.path,
		databases: [],
	};
}

/** The identifier of the folder a key names, `null` for an instance name. */
export function checkoutIdOf(key: string): string | null {
	return key.startsWith(CHECKOUT_KEY_PREFIX)
		? key.slice(CHECKOUT_KEY_PREFIX.length)
		: null;
}
