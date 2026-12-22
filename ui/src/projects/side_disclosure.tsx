import { type ReactNode, useId, useState } from 'react';

import { Icon } from '#shell/icons.tsx';

type SideDisclosureProps = {
	/** Counts what is inside: the text of the button. */
	label: string;
	/** Renders nothing, without forgetting what the user chose. */
	isEmpty: boolean;
	/** A search shows what it finds, with nothing to toggle. */
	isSearching: boolean;
	/** Until the user toggles it. */
	isOpenByDefault?: boolean;
	children: (listId: string, isOpen: boolean) => ReactNode;
};

export function SideDisclosure({
	label,
	isEmpty,
	isSearching,
	isOpenByDefault = false,
	children,
}: Readonly<SideDisclosureProps>) {
	const [isOpenByUser, setIsOpenByUser] = useState<boolean | null>(null);
	const listId = useId();
	const isOpen = isSearching || (isOpenByUser ?? isOpenByDefault);

	if (isEmpty) return null;
	return (
		<div className="side-others">
			{isSearching ? (
				<p className="side-others-count">{label}</p>
			) : (
				<button
					type="button"
					className="side-disclosure"
					aria-expanded={isOpen}
					aria-controls={listId}
					onClick={() => setIsOpenByUser(!isOpen)}
				>
					<Icon name="chevron" />
					{label}
				</button>
			)}
			{children(listId, isOpen)}
		</div>
	);
}
