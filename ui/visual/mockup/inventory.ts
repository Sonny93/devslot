/** The repositories of the machine, as the mockup adds them to the listing. */

import { foldText } from '#format.ts';
import { instancesOf, matchesSearch } from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';

export type CheckoutKind = 'worktree' | 'clone' | 'leftover' | 'broken_link';

export type Checkout = {
	id: string;
	kind: CheckoutKind;
	path: string;
	branch: string | null;
	instance: string | null;
	is_empty?: boolean;
};

export type Landing = {
	date: string;
	branch: string;
	target: string;
	base: string;
	remote_branch: string;
};

export type Project = {
	name: string;
	path: string;
	state: 'ready' | 'to_configure' | null;
	is_ambiguous: boolean;
	last_landing: Landing | null;
	checkouts: Checkout[];
};

export type InventoryListing = Listing & {
	projects: Project[];
	projects_partial: boolean;
};

function isInventory(listing: Listing): listing is InventoryListing {
	return 'projects' in listing && Array.isArray(listing.projects);
}

export function projectsOf(listing: Listing | undefined): Project[] {
	return listing && isInventory(listing) ? listing.projects : [];
}

export function isPartialListing(listing: Listing | undefined): boolean {
	return Boolean(listing && isInventory(listing) && listing.projects_partial);
}

export function folderNameOf(path: string): string {
	return path.slice(path.lastIndexOf('/') + 1);
}

export function parentNameOf(path: string): string {
	return folderNameOf(path.slice(0, path.lastIndexOf('/')));
}

/** Projects with a state or a folder of their own: the others are only named. */
function isListedProject(project: Project): boolean {
	return project.state !== null || project.checkouts.length > 0;
}

function byName(left: Project, right: Project): number {
	return (
		left.name.localeCompare(right.name) || left.path.localeCompare(right.path)
	);
}

export function listedProjects(projects: readonly Project[]): Project[] {
	return projects.filter(isListedProject).toSorted(byName);
}

export function otherRepositories(projects: readonly Project[]): Project[] {
	return projects
		.filter((project) => !isListedProject(project))
		.toSorted(byName);
}

/** Without any, a project has no app to sum up and nothing to filter. */
export function hasInstance(project: Project): boolean {
	return project.checkouts.some((checkout) => checkout.instance !== null);
}

export function worktreeCountOf(projects: readonly Project[]): number {
	return projects
		.flatMap((project) => project.checkouts)
		.filter((checkout) => checkout.kind === 'worktree').length;
}

export function instancesOfProject(
	listing: Listing | undefined,
	project: Project
): Instance[] {
	const names = new Set(project.checkouts.map((checkout) => checkout.instance));
	return instancesOf(listing).filter((instance) => names.has(instance.name));
}

function includesQuery(
	texts: readonly (string | null)[],
	query: string
): boolean {
	const needle = foldText(query).trim();
	return texts.some((text) => foldText(text).includes(needle));
}

export function matchesCheckout(checkout: Checkout, query: string): boolean {
	const { path, branch } = checkout;
	return includesQuery([folderNameOf(path), path, branch], query);
}

export function matchesRepository(project: Project, query: string): boolean {
	return includesQuery([project.name, project.path], query);
}

export function matchesProject(
	listing: Listing | undefined,
	project: Project,
	query: string
): boolean {
	return (
		matchesRepository(project, query) ||
		project.checkouts.some((checkout) => matchesCheckout(checkout, query)) ||
		instancesOfProject(listing, project).some((instance) =>
			matchesSearch(instance, query)
		)
	);
}
