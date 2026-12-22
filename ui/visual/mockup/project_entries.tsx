import { Trans } from '@lingui/react/macro';
import type { ReactNode } from 'react';

import type { Listing } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';
import {
	instancesOfProject,
	isPartialListing,
	listedProjects,
	matchesProject,
	matchesRepository,
	otherRepositories,
	projectsOf,
} from '#ui/visual/mockup/inventory.ts';
import { OtherRepositories } from '#ui/visual/mockup/other_repositories.tsx';
import { useForcedPartialList } from '#ui/visual/mockup/partial_store.ts';
import { ProjectEntry } from '#ui/visual/mockup/project_entry.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type ProjectEntriesProps = {
	listing: Listing | undefined;
	/** The path of the project shown, `undefined` outside the lists. */
	current: string | null | undefined;
	query: string;
	onSelectProject: (path: string) => void;
	/** The "All projects" entry. */
	children: ReactNode;
};

export function ProjectEntries({
	listing,
	current,
	query,
	onSelectProject,
	children,
}: Readonly<ProjectEntriesProps>) {
	const texts = useTexts();
	const isForcedPartial = useForcedPartialList();
	const projects = projectsOf(listing);
	const listed = listedProjects(projects).filter((project) =>
		matchesProject(listing, project, query)
	);
	const others = otherRepositories(projects);
	const isSearchEmpty =
		query.trim() !== '' &&
		listed.length === 0 &&
		!others.some((repository) => matchesRepository(repository, query));
	const isPartial = isForcedPartial || isPartialListing(listing);

	if (isSearchEmpty) {
		return (
			<p className="side-empty">
				<Trans>No project matches.</Trans>
			</p>
		);
	}
	return (
		<>
			{children}
			{listed.map((project) => (
				<ProjectEntry
					key={project.path}
					project={project}
					instances={instancesOfProject(listing, project)}
					isCurrent={current === project.path}
					onSelect={() => onSelectProject(project.path)}
				/>
			))}
			<OtherRepositories repositories={others} query={query} />
			{isPartial && (
				<p className="side-partial">
					<Icon name="foreign" />
					<span>{texts.partialList}</span>
				</p>
			)}
		</>
	);
}
