import { plural, t } from '@lingui/core/macro';

import { formatMemory } from '#format.ts';
import { instancesOf, projectLabel } from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';
import {
	hasInstance,
	instancesOfProject,
	projectsOf,
	worktreeCountOf,
} from '#projects/inventory.ts';
import { kindCountsText } from '#projects/kind_texts.ts';
import type { Project } from '#projects/types.ts';
import type { PageName } from '#route/fragment.ts';

export type Heading = {
	title: string;
	crumb: string;
	summary: string;
};

export function runningAppCount(instances: readonly Instance[]): number {
	return instances.filter((instance) => instance.app?.state === 'running')
		.length;
}

export function runningServerCount(listing: Listing | undefined): number {
	return (listing?.shared ?? []).filter((server) => server.state === 'running')
		.length;
}

function sumOfMemory(bytes: readonly (number | null | undefined)[]): string {
	return formatMemory(
		bytes.reduce<number>((sum, used) => sum + (used ?? 0), 0)
	);
}

function servicesHeading(listing: Listing): Heading {
	const servers = listing.shared ?? [];
	const served = instancesOf(listing).filter((instance) =>
		instance.ports.some((port) => port.shared)
	);
	const serverCount = plural(servers.length, {
		one: '# shared server',
		other: '# shared servers',
	});
	const servedCount = plural(served.length, {
		one: '# instance',
		other: '# instances',
	});
	const counts = t`${serverCount} for ${servedCount}`;
	const memory = sumOfMemory(servers.map((server) => server.memory_bytes));
	return {
		title: t`Services`,
		crumb: t`services`,
		summary: `${counts}, ${memory}.`,
	};
}

/** Of a project without instance: its worktrees, or what it holds instead. */
function foldersSummary(project: Project): string {
	const total = worktreeCountOf([project]);
	if (total > 0) {
		return `${plural(total, { one: '# worktree', other: '# worktrees' })}.`;
	}
	const counts = kindCountsText(project.checkouts);
	return counts && `${counts}.`;
}

function appsSummary(listing: Listing, project: Project | undefined): string {
	const instances = project
		? instancesOfProject(listing, project)
		: instancesOf(listing);
	const running = instances.filter(
		(instance) => instance.app?.state === 'running'
	);
	const total = worktreeCountOf(project ? [project] : projectsOf(listing));
	const summary = [
		plural(total, { one: '# worktree', other: '# worktrees' }),
		plural(running.length, { one: '# app running', other: '# apps running' }),
		sumOfMemory(running.map((instance) => instance.app?.memory_bytes)),
	].join(', ');
	return `${summary}.`;
}

function instancesHeading(listing: Listing, path: string | null): Heading {
	const project = projectsOf(listing).find((each) => each.path === path);
	if (project === undefined) {
		return {
			title: t`All projects`,
			crumb: t`overview`,
			summary: appsSummary(listing, undefined),
		};
	}
	return {
		title: projectLabel(project.name),
		crumb: t`project`,
		summary: hasInstance(project)
			? appsSummary(listing, project)
			: foldersSummary(project),
	};
}

/** `listing` is `undefined` until a first read succeeds. */
export function headingOf(
	listing: Listing | undefined,
	page: PageName,
	projectPath: string | null
): Heading {
	const heading =
		page === 'services'
			? servicesHeading(listing ?? {})
			: instancesHeading(listing ?? {}, projectPath);
	return listing === undefined
		? { ...heading, summary: t`Nothing read yet.` }
		: heading;
}
