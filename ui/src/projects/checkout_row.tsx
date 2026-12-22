import { useLingui } from '@lingui/react/macro';

import { holdFocus } from '#instances/list/hold_focus.ts';
import { BrokenLinkNote } from '#projects/broken_link_note.tsx';
import { folderNameOf, pathBesideProject } from '#projects/inventory.ts';
import { LeftoverRow } from '#projects/leftover_row.tsx';
import { RowContent } from '#projects/row_content.tsx';
import type { Checkout, Project } from '#projects/types.ts';
import { UnregisteredRow } from '#projects/unregistered_row.tsx';

type CheckoutRowProps = { checkout: Checkout; project: Project };

/** A folder of a project that has no instance: its row opens no panel. */
export function CheckoutRow({ checkout, project }: Readonly<CheckoutRowProps>) {
	const { t } = useLingui();
	const { kind, path } = checkout;
	const name = folderNameOf(path);

	if (kind === 'worktree') {
		return <UnregisteredRow checkout={checkout} project={project} />;
	}
	if (kind === 'leftover') {
		return <LeftoverRow checkout={checkout} project={project} />;
	}
	const isClone = kind === 'clone';
	return (
		<li ref={holdFocus} className="row row-static">
			<RowContent
				checkout={checkout}
				heading={isClone ? pathBesideProject(project, path) : name}
				remark={
					isClone ? t`Listed only: devslot does not manage clones.` : undefined
				}
				note={
					kind === 'broken_link' && (
						<BrokenLinkNote checkout={checkout} name={name} />
					)
				}
			/>
		</li>
	);
}
