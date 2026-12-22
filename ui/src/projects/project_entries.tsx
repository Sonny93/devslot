import { Trans } from '@lingui/react/macro';
import type { ReactNode } from 'react';

import type { Listing } from '#instances/types.ts';
import {
	instancesOfProject,
	isFoldedProject,
	listedProjects,
	matchesProject,
	matchesRepository,
	otherRepositories,
	projectsOf,
} from '#projects/inventory.ts';
import { OtherRepositories } from '#projects/other_repositories.tsx';
import { ProjectEntry } from '#projects/project_entry.tsx';
import { ProjectsToConfigure } from '#projects/projects_to_configure.tsx';
import type { Project } from '#projects/types.ts';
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
	const listed = listedProjects(projects);
	const found = listed.filter((project) =>
		matchesProject(listing, project, query)
	);
	const others = otherRepositories(projects);
	const isSearching = query.trim() !== '';
	const isSearchEmpty =
		isSearching &&
		found.length === 0 &&
		!others.some((repository) => matchesRepository(repository, query));
	const isFoldOpenByDefault =
		listed.every(isFoldedProject) ||
		listed.some(
			(project) => isFoldedProject(project) && project.path === current
		);
	const renderEntry = (project: Project) => (
		<ProjectEntry
			key={project.path}
			project={project}
			instances={instancesOfProject(listing, project)}
			isCurrent={current === project.path}
			isStateHidden={isFoldedProject(project)}
			onSelect={() => onSelectProject(project.path)}
		/>
	);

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
			{found.filter((project) => !isFoldedProject(project)).map(renderEntry)}
			<ProjectsToConfigure
				projects={found.filter(isFoldedProject)}
				isSearching={isSearching}
				isOpenByDefault={isFoldOpenByDefault}
				renderEntry={renderEntry}
			/>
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
