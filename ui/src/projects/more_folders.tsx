import { plural } from '@lingui/core/macro';
import { Trans } from '@lingui/react/macro';

import { kindCountsText } from '#projects/kind_texts.ts';
import type { Checkout } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

type MoreFoldersProps = {
	/** The folders of the project that have no instance. */
	folders: readonly Checkout[];
	onOpen: () => void;
};

/** The last line of a group: what the page of the project holds besides. */
export function MoreFolders({ folders, onOpen }: Readonly<MoreFoldersProps>) {
	const details = kindCountsText(folders);
	const count = folders.length;
	const total = plural(count, {
		one: '# other folder',
		other: '# other folders',
	});

	return (
		<li className="more-folders">
			<button type="button" onClick={onOpen}>
				<span>
					<Trans>
						<span data-single-line="">{total}:</span> {details}
					</Trans>
				</span>
				<Icon name="chevron" />
			</button>
		</li>
	);
}
