/** What each project shows under the current filters and search. */

import {
	type Selection,
	instancesOf,
	matchesSearch,
	visibleInstances,
} from '#instances/instances.ts';
import type { Instance, Snapshot } from '#instances/types.ts';
import {
	hasInstance,
	instancesOfProject,
	listedProjects,
	matchesCheckout,
	matchesProject,
	projectsOf,
} from '#projects/inventory.ts';
import type { Checkout, CheckoutKind, Project } from '#projects/types.ts';

export const KIND_ORDER: readonly CheckoutKind[] = [
	'worktree',
	'clone',
	'leftover',
	'broken_link',
];

export type Group = {
	project: Project;
	instances: readonly Instance[];
	/** Rows of the folders without instance: on the page of the project. */
	rows: readonly Checkout[];
	/** Counted in a last line: on the page of all projects. */
	others: readonly Checkout[];
};

type GroupInputs = {
	snapshot: Snapshot;
	selection: Readonly<Selection>;
	/** The instances the filters keep, the search aside. */
	filtered: ReadonlySet<Instance>;
};

function foldersWithoutInstance(project: Project): Checkout[] {
	return project.checkouts
		.filter((checkout) => checkout.instance === null)
		.toSorted(
			(left, right) =>
				KIND_ORDER.indexOf(left.kind) - KIND_ORDER.indexOf(right.kind)
		);
}

/** The instances the filters keep and the search finds, by name or by folder. */
function shownInstancesOf(
	project: Project,
	{ snapshot, selection, filtered }: GroupInputs
): Instance[] {
	const { query } = selection;
	const foundByFolder = new Set(
		project.checkouts
			.filter((checkout) => matchesCheckout(checkout, query))
			.map((checkout) => checkout.instance)
	);
	return instancesOfProject(snapshot.listing, project).filter(
		(instance) =>
			filtered.has(instance) &&
			(matchesSearch(instance, query) || foundByFolder.has(instance.name))
	);
}

function groupOf(project: Project, inputs: GroupInputs): Group {
	const { snapshot, selection } = inputs;
	const { filterId, sessionFilterId, query } = selection;
	const instances = shownInstancesOf(project, inputs);
	const isOwnPage = selection.project !== null;
	const isBare = !hasInstance(project);
	// The page of a project without instance has no filter to undo.
	const showsFolders =
		(filterId === 'all' && sessionFilterId === 'all') || (isOwnPage && isBare);
	const folders = showsFolders ? foldersWithoutInstance(project) : [];
	const isCounted =
		instances.length > 0 ||
		(isBare && matchesProject(snapshot.listing, project, query));
	return {
		project,
		instances,
		rows: isOwnPage
			? folders.filter((folder) => matchesCheckout(folder, query))
			: [],
		others: !isOwnPage && isCounted ? folders : [],
	};
}

export function groupsOf(
	snapshot: Snapshot,
	selection: Readonly<Selection>
): Group[] {
	const { listing, read_at: readAt } = snapshot;
	const filtered = new Set(
		visibleInstances(instancesOf(listing), { ...selection, query: '' }, readAt)
	);
	return listedProjects(projectsOf(listing))
		.filter(
			(project) =>
				selection.project === null || project.path === selection.project
		)
		.map((project) => groupOf(project, { snapshot, selection, filtered }))
		.filter(
			({ instances, rows, others }) =>
				instances.length + rows.length + others.length > 0
		);
}

/** The instances listed, and the folders listed or counted beside them. */
export function shownCountsOf(groups: readonly Group[]): {
	instances: number;
	folders: number;
} {
	return {
		instances: groups.flatMap((group) => group.instances).length,
		folders: groups.flatMap((group) => [...group.rows, ...group.others]).length,
	};
}
