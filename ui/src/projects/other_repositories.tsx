import { plural } from '@lingui/core/macro';
import { useId, useState } from 'react';

import { matchesRepository } from '#projects/inventory.ts';
import type { Project } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

type OtherRepositoriesProps = {
	repositories: readonly Project[];
	query: string;
};

/** Repositories devslot knows nothing about: names only, nothing to open. */
export function OtherRepositories({
	repositories,
	query,
}: Readonly<OtherRepositoriesProps>) {
	const [isOpenByUser, setIsOpenByUser] = useState(false);
	const listId = useId();
	const shown = repositories.filter((repository) =>
		matchesRepository(repository, query)
	);
	const isOpen = isOpenByUser || query.trim() !== '';
	const count = shown.length;

	if (shown.length === 0) return null;
	return (
		<div className="side-others">
			<button
				type="button"
				className="side-disclosure"
				aria-expanded={isOpen}
				aria-controls={listId}
				onClick={() => setIsOpenByUser(!isOpen)}
			>
				<Icon name="chevron" />
				{plural(count, {
					one: '# other repository',
					other: '# other repositories',
				})}
			</button>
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
		</div>
	);
}
