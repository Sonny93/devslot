/** What each project shows under the current filters and search. */

import { matchesSearch } from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';
import {
	type Checkout,
	type CheckoutKind,
	type Project,
	hasInstance,
	instancesOfProject,
	listedProjects,
	matchesCheckout,
	matchesProject,
	projectsOf,
} from '#ui/visual/mockup/inventory.ts';

const KIND_ORDER: readonly CheckoutKind[] = [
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
	listing: Listing;
	/** The instances the filters keep, the search aside. */
	filtered: readonly Instance[];
	projectPath: string | null;
	query: string;
	isUnfiltered: boolean;
};

function foldersWithoutInstance(project: Project): Checkout[] {
	return project.checkouts
		.filter((checkout) => checkout.instance === null)
		.toSorted(
			(left, right) =>
				KIND_ORDER.indexOf(left.kind) - KIND_ORDER.indexOf(right.kind)
		);
}

function groupOf(
	project: Project,
	{ listing, filtered, projectPath, query, isUnfiltered }: GroupInputs
): Group {
	const byPath = new Set(
		project.checkouts
			.filter((checkout) => matchesCheckout(checkout, query))
			.map((checkout) => checkout.instance)
	);
	const instances = instancesOfProject(listing, project).filter(
		(instance) =>
			filtered.includes(instance) &&
			(matchesSearch(instance, query) || byPath.has(instance.name))
	);
	const isOwnPage = projectPath !== null;
	const isBare = !hasInstance(project);
	// The page of a project without instance has no filter to undo.
	const showsFolders = isUnfiltered || (isOwnPage && isBare);
	const folders = showsFolders ? foldersWithoutInstance(project) : [];
	const isCounted =
		instances.length > 0 || (isBare && matchesProject(listing, project, query));
	return {
		project,
		instances,
		rows: isOwnPage
			? folders.filter((folder) => matchesCheckout(folder, query))
			: [],
		others: !isOwnPage && isCounted ? folders : [],
	};
}

export function groupsOf(inputs: Readonly<GroupInputs>): Group[] {
	const { listing, projectPath } = inputs;
	return listedProjects(projectsOf(listing))
		.filter((project) => projectPath === null || project.path === projectPath)
		.map((project) => groupOf(project, inputs))
		.filter(
			({ instances, rows, others }) =>
				instances.length + rows.length + others.length > 0
		);
}
