import { plural } from '@lingui/core/macro';

import { matchesRepository } from '#projects/inventory.ts';
import { SideDisclosure } from '#projects/side_disclosure.tsx';
import type { Project } from '#projects/types.ts';

type OtherRepositoriesProps = {
	repositories: readonly Project[];
	query: string;
};

/** Repositories devslot knows nothing about: names only, nothing to open. */
export function OtherRepositories({
	repositories,
	query,
}: Readonly<OtherRepositoriesProps>) {
	const shown = repositories.filter((repository) =>
		matchesRepository(repository, query)
	);
	const count = shown.length;
	const total = plural(count, {
		one: '# other repository',
		other: '# other repositories',
	});

	return (
		<SideDisclosure
			label={total}
			isEmpty={count === 0}
			isSearching={query.trim() !== ''}
		>
			{(listId, isOpen) => (
				<ul id={listId} className="side-repositories" hidden={!isOpen}>
					{shown.map((repository) => (
						<li
							key={repository.path}
							className="ellipsis"
							title={repository.path}
						>
							{repository.name}
						</li>
					))}
				</ul>
			)}
		</SideDisclosure>
	);
}
