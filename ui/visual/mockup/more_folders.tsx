import { Icon } from '#shell/icons.tsx';
import type { Checkout } from '#ui/visual/mockup/inventory.ts';
import { kindCountsText } from '#ui/visual/mockup/kind_counts.ts';
import { countText, useTexts } from '#ui/visual/mockup/texts.ts';

type MoreFoldersProps = {
	/** The folders of the project that have no instance. */
	folders: readonly Checkout[];
	onOpen: () => void;
};

/** The last line of a group: what the page of the project holds besides. */
export function MoreFolders({ folders, onOpen }: Readonly<MoreFoldersProps>) {
	const texts = useTexts();
	const details = kindCountsText(texts, folders);
	const total = countText(texts, texts.otherFolders, folders.length);

	return (
		<li className="more-folders">
			<button type="button" onClick={onOpen}>
				<span>
					<span data-single-line>
						{total}
						{texts.colon}
					</span>{' '}
					{details}
				</span>
				<Icon name="chevron" />
			</button>
		</li>
	);
}
