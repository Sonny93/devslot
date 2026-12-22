import { i18n } from '@lingui/core';
import { plural, t } from '@lingui/core/macro';

import type { Listing } from '#instances/types.ts';
import type { PageName } from '#route/fragment.ts';
import { type Heading, headingOf } from '#shell/summary.ts';
import {
	type Project,
	hasInstance,
	instancesOfProject,
	projectsOf,
	worktreeCountOf,
} from '#ui/visual/mockup/inventory.ts';
import { kindCountsText } from '#ui/visual/mockup/kind_counts.ts';
import { textsOf } from '#ui/visual/mockup/texts.ts';

/** Of a project without instance: its worktrees, or what it holds instead. */
function foldersSummary(project: Project): string {
	const total = worktreeCountOf([project]);
	if (total > 0) {
		return `${plural(total, { one: '# worktree', other: '# worktrees' })}.`;
	}
	const counts = kindCountsText(textsOf(i18n.locale), project.checkouts);
	return counts && `${counts}.`;
}

/** The heading of the interface, with the worktrees counted from the folders. */
export function mockupHeadingOf(
	listing: Listing | undefined,
	page: PageName,
	project: Project | undefined
): Heading {
	if (listing === undefined || page === 'services') {
		return headingOf(listing, page, null);
	}
	const scoped = project
		? { ...listing, instances: instancesOfProject(listing, project) }
		: listing;
	const heading = headingOf(scoped, page, null);
	const total = worktreeCountOf(project ? [project] : projectsOf(listing));
	const worktrees = plural(total, {
		one: '# worktree',
		other: '# worktrees',
	});
	return {
		title: project?.name ?? heading.title,
		crumb: project ? t`project` : heading.crumb,
		summary:
			project && !hasInstance(project)
				? foldersSummary(project)
				: heading.summary.replace(/^[^,]+/, worktrees),
	};
}
