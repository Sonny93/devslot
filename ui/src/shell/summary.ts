import { plural, t } from '@lingui/core/macro';

import { formatMemory } from '#format.ts';
import {
	groupByProject,
	instancesOf,
	matchesSearch,
	projectLabel,
} from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';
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

/** A project stays listed while the search matches one of its instances. */
export function projectEntries(instances: readonly Instance[], query = '') {
	return groupByProject(instances)
		.filter((group) =>
			group.instances.some((instance) => matchesSearch(instance, query))
		)
		.map((group) => ({
			name: group.name,
			total: group.instances.length,
			running: runningAppCount(group.instances),
		}));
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

function instancesHeading(listing: Listing, project: string | null): Heading {
	const all = instancesOf(listing);
	const scoped =
		project === null
			? all
			: (groupByProject(all).find((group) => group.name === project)
					?.instances ?? []);
	const running = scoped.filter(
		(instance) => instance.app?.state === 'running'
	);
	const summary = [
		plural(scoped.length, { one: '# worktree', other: '# worktrees' }),
		plural(running.length, { one: '# app running', other: '# apps running' }),
		sumOfMemory(running.map((instance) => instance.app?.memory_bytes)),
	].join(', ');
	return {
		title: project === null ? t`All projects` : projectLabel(project),
		crumb: project === null ? t`overview` : t`project`,
		summary: `${summary}.`,
	};
}

/** `listing` is `undefined` until a first read succeeds. */
export function headingOf(
	listing: Listing | undefined,
	page: PageName,
	project: string | null
): Heading {
	const heading =
		page === 'services'
			? servicesHeading(listing ?? {})
			: instancesHeading(listing ?? {}, project);
	return listing === undefined
		? { ...heading, summary: t`Nothing read yet.` }
		: heading;
}
