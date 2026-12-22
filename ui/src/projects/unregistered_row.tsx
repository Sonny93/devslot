import { useLingui } from '@lingui/react/macro';
import { ContextMenu, Menu, MenuItem } from '@minimalstuff/ui';

import { copyPath } from '#actions/copy_path.ts';
import { holdFocus } from '#instances/list/hold_focus.ts';
import { usePage } from '#page/page_context.ts';
import { RowContent } from '#projects/row_content.tsx';
import type { Checkout, Project } from '#projects/types.ts';
import { openRemovalWindow } from '#removal/open_removal_window.tsx';
import { subjectOfCheckout } from '#removal/removal_subject.ts';
import { Icon } from '#shell/icons.tsx';

type UnregisteredRowProps = { checkout: Checkout; project: Project };

/** A worktree `git worktree add` made: nothing to run, its path to copy. */
export function UnregisteredRow({
	checkout,
	project,
}: Readonly<UnregisteredRowProps>) {
	const { t } = useLingui();
	const { snapshot } = usePage();
	const subject = subjectOfCheckout(checkout, project);
	const { key, name } = subject;
	const remove = () =>
		openRemovalWindow({
			subject,
			machine: snapshot.machine,
			openerSelector: `[data-menu-of="${CSS.escape(key)}"]`,
		});
	const items = (
		<>
			<MenuItem onClick={() => copyPath(checkout.path)}>
				<span data-single-line="">{t`Copy the path`}</span>
			</MenuItem>
			<MenuItem danger onClick={remove}>
				<span data-single-line="">{t`Remove the worktree…`}</span>
			</MenuItem>
		</>
	);

	return (
		<li ref={holdFocus} className="row row-static row-menu">
			<ContextMenu
				aria-label={t`Actions of ${name}`}
				panelClassName="instance-menu"
				items={items}
			>
				<RowContent
					checkout={checkout}
					heading={name}
					controls={
						<Menu
							align="end"
							panelClassName="instance-menu"
							trigger={
								<button
									type="button"
									className="button button-ghost button-icon"
									aria-label={t`Other actions for ${name}`}
									data-menu-of={key}
								>
									<Icon name="more" />
								</button>
							}
						>
							{items}
						</Menu>
					}
				/>
			</ContextMenu>
		</li>
	);
}
