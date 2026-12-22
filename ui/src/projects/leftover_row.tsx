import { Trans, useLingui } from '@lingui/react/macro';

import { holdFocus } from '#instances/list/hold_focus.ts';
import { usePage } from '#page/page_context.ts';
import { CommandBox } from '#projects/command_box.tsx';
import { folderNameOf } from '#projects/inventory.ts';
import { RowContent } from '#projects/row_content.tsx';
import type { Checkout, Project } from '#projects/types.ts';
import { openRemovalWindow } from '#removal/open_removal_window.tsx';
import { subjectOfCheckout } from '#removal/removal_subject.ts';
import { forcedRemovalCommandOf } from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

type LeftoverRowProps = { checkout: Checkout; project: Project };

function RemoveButton({ checkout, project }: Readonly<LeftoverRowProps>) {
	const { t } = useLingui();
	const { snapshot } = usePage();
	const subject = subjectOfCheckout(checkout, project);
	const { key, name } = subject;
	const open = () =>
		openRemovalWindow({
			subject,
			machine: snapshot.machine,
			openerSelector: `[data-leftover="${CSS.escape(key)}"]`,
		});

	return (
		<button type="button" className="button" data-leftover={key} onClick={open}>
			{t`Remove…`}
			<span className="visually-hidden"> {name}</span>
		</button>
	);
}

/** Only a terminal deletes files git cannot check: the page gives the command. */
function FilesNote({ checkout }: Readonly<{ checkout: Checkout }>) {
	return (
		<div className="row-note row-note-warn">
			<Icon name="foreign" />
			<div className="note-text">
				<p>
					<Trans>
						This folder holds files that git cannot check. This command lists
						them, then asks for confirmation:
					</Trans>
				</p>
				<CommandBox
					command={forcedRemovalCommandOf(checkout.id)}
					name={folderNameOf(checkout.path)}
				/>
			</div>
		</div>
	);
}

/**
 * A folder git does not know. `is_empty` says which removal it has; without it
 * (a `ds` that cannot say) nothing is offered.
 */
export function LeftoverRow({ checkout, project }: Readonly<LeftoverRowProps>) {
	const { t } = useLingui();
	const { is_empty: isEmpty } = checkout;

	return (
		<li ref={holdFocus} className="row row-static">
			<RowContent
				checkout={checkout}
				heading={folderNameOf(checkout.path)}
				remark={isEmpty ? t`No file, only empty folders.` : undefined}
				controls={
					isEmpty && <RemoveButton checkout={checkout} project={project} />
				}
				note={isEmpty === false && <FilesNote checkout={checkout} />}
			/>
		</li>
	);
}
