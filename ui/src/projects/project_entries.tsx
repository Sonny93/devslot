import { Trans } from '@lingui/react/macro';
import type { ReactNode } from 'react';

import type { Listing } from '#instances/types.ts';
import {
	instancesOfProject,
	listedProjects,
	matchesProject,
	matchesRepository,
	otherRepositories,
	projectsOf,
} from '#projects/inventory.ts';
import { OtherRepositories } from '#projects/other_repositories.tsx';
import { ProjectEntry } from '#projects/project_entry.tsx';
import { Icon } from '#shell/icons.tsx';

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
	const projects = projectsOf(listing);
	const listed = listedProjects(projects).filter((project) =>
		matchesProject(listing, project, query)
	);
	const others = otherRepositories(projects);
	const isSearchEmpty =
		query.trim() !== '' &&
		listed.length === 0 &&
		!others.some((repository) => matchesRepository(repository, query));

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
			{listing?.projects_partial && (
				<p className="side-partial">
					<Icon name="foreign" />
					<span>
						<Trans>
							Partial list: too many folders to walk, some repositories may be
							missing.
						</Trans>
					</span>
				</p>
			)}
		</>
	);
}
