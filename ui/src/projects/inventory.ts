import { foldText } from '#format.ts';
import {
	groupByProject,
	instancesOf,
	matchesSearch,
	projectLabel,
} from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';
import type { Checkout, Project } from '#projects/types.ts';

function checkoutOf(instance: Instance): Checkout {
	const { name, path, branch } = instance;
	return { id: name, kind: 'worktree', path, branch, instance: name };
}

/**
 * The instances no listed project holds, grouped by their project name: all of
 * them with a `ds` that lists no project. A name is never a path, so it can
 * stand for one.
 */
function unlistedProjects(
	instances: readonly Instance[],
	listed: readonly Project[]
): Project[] {
	const held = new Set(
		listed.flatMap((project) =>
			project.checkouts.map((checkout) => checkout.instance)
		)
	);
	const unlisted = instances.filter((instance) => !held.has(instance.name));
	return groupByProject(unlisted).map((group) => ({
		name: group.name,
		path: group.name,
		state: null,
		is_ambiguous: false,
		last_landing: null,
		checkouts: group.instances.map(checkoutOf),
	}));
}

export function projectsOf(listing: Listing | undefined): Project[] {
	const listed = Array.isArray(listing?.projects) ? listing.projects : [];
	return [...listed, ...unlistedProjects(instancesOf(listing), listed)];
}

/** `null`, that is all projects, once the listing no longer holds `path`. */
export function listedPathOf(
	listing: Listing | undefined,
	path: string | null
): string | null {
	return projectsOf(listing).some((project) => project.path === path)
		? path
		: null;
}

export function folderNameOf(path: string): string {
	return path.slice(path.lastIndexOf('/') + 1);
}

export function parentNameOf(path: string): string {
	return folderNameOf(path.slice(0, path.lastIndexOf('/')));
}

/** The name of a project, and what tells it from another of the same name. */
export function displayNameOf(project: Project): string {
	const label = projectLabel(project.name);
	return project.is_ambiguous
		? `${label} ${parentNameOf(project.path)}`
		: label;
}

/** `path` from the folder that holds the repository, when it is under it. */
export function pathBesideProject(project: Project, path: string): string {
	const folder = project.path.slice(0, project.path.lastIndexOf('/') + 1);
	return folder !== '' && path.startsWith(folder)
		? path.slice(folder.length)
		: path;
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

/** To configure and without any folder: folded in the project column. */
export function isFoldedProject(project: Project): boolean {
	return project.state === 'to_configure' && project.checkouts.length === 0;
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

/** What the folder of an instance is, when a project lists it. */
export function checkoutOfInstance(
	listing: Listing | undefined,
	name: string
): Checkout | undefined {
	return listing?.projects
		?.flatMap((project) => project.checkouts)
		.find((checkout) => checkout.instance === name);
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
	return includesQuery([projectLabel(project.name), project.path], query);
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
