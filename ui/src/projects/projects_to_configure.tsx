import { plural } from '@lingui/core/macro';
import type { ReactNode } from 'react';

import { SideDisclosure } from '#projects/side_disclosure.tsx';
import type { Project } from '#projects/types.ts';

type ProjectsToConfigureProps = {
	/** The ones the search finds. */
	projects: readonly Project[];
	isSearching: boolean;
	/** The project shown is one of them, or no other project is listed. */
	isOpenByDefault: boolean;
	renderEntry: (project: Project) => ReactNode;
};

export function ProjectsToConfigure({
	projects,
	isSearching,
	isOpenByDefault,
	renderEntry,
}: Readonly<ProjectsToConfigureProps>) {
	const count = projects.length;
	const total = plural(count, {
		one: '# project to configure',
		other: '# projects to configure',
	});

	return (
		<SideDisclosure
			label={total}
			isEmpty={count === 0}
			isSearching={isSearching}
			isOpenByDefault={isOpenByDefault}
		>
			{(listId, isOpen) => (
				<fieldset
					id={listId}
					className="side-folded"
					aria-label={total}
					hidden={!isOpen}
				>
					{projects.map(renderEntry)}
				</fieldset>
			)}
		</SideDisclosure>
	);
}
