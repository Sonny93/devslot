import { useId, useState } from 'react';

import { Icon } from '#shell/icons.tsx';
import {
	type Project,
	matchesRepository,
} from '#ui/visual/mockup/inventory.ts';
import { countText, useTexts } from '#ui/visual/mockup/texts.ts';

type OtherRepositoriesProps = {
	repositories: readonly Project[];
	query: string;
};

/** Repositories devslot knows nothing about: names only, nothing to open. */
export function OtherRepositories({
	repositories,
	query,
}: Readonly<OtherRepositoriesProps>) {
	const texts = useTexts();
	const [isOpenByUser, setIsOpenByUser] = useState(false);
	const listId = useId();
	const isSearching = query.trim() !== '';
	const shown = repositories.filter((repository) =>
		matchesRepository(repository, query)
	);
	const isOpen = isOpenByUser || isSearching;
	const toggle = () => setIsOpenByUser(!isOpen);

	if (shown.length === 0) return null;
	return (
		<div className="side-others">
			<button
				type="button"
				className="side-disclosure"
				aria-expanded={isOpen}
				aria-controls={listId}
				onClick={toggle}
			>
				<Icon name="chevron" />
				{countText(texts, texts.otherRepositories, shown.length)}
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
