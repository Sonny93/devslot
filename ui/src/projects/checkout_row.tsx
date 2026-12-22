import { useLingui } from '@lingui/react/macro';
import { ContextMenu, Menu, MenuItem } from '@minimalstuff/ui';
import type { ReactNode } from 'react';

import { copyPath } from '#actions/copy_path.ts';
import { holdFocus } from '#instances/list/hold_focus.ts';
import { BrokenLinkNote } from '#projects/broken_link_note.tsx';
import { folderNameOf, pathBesideProject } from '#projects/inventory.ts';
import { kindTagText } from '#projects/kind_texts.ts';
import type { Checkout, Project } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

type RowContentProps = {
	checkout: Checkout;
	heading: string;
	/** A muted sentence under the path. */
	remark?: string;
	controls?: ReactNode;
	note?: ReactNode;
};

/** The layout of an instance row, for a folder that has none. */
function RowContent({
	checkout,
	heading,
	remark,
	controls,
	note,
}: Readonly<RowContentProps>) {
	const { kind, branch, path } = checkout;
	const tagClass = kind === 'broken_link' ? 'tag tag-idle' : 'tag';

	return (
		<div className="row-body">
			<div className="row-top">
				<div className="row-main">
					<div className="row-heading">
						<span className="row-title" data-may-break="path">
							{heading}
						</span>
						<span className={tagClass}>{kindTagText(kind)}</span>
					</div>
					<div className="row-status muted-small">
						{branch && (
							<span className="mono" data-may-break="branch">
								{branch}
							</span>
						)}
						<span className="mono" data-may-break="path">
							{path}
						</span>
					</div>
					{remark && <p className="row-remark muted-small">{remark}</p>}
				</div>
				{controls && (
					<div className="row-aside row-aside-end">
						<div className="row-controls">{controls}</div>
					</div>
				)}
			</div>
			{note}
		</div>
	);
}

/** A worktree `git worktree add` made: nothing to run, its path to copy. */
function UnregisteredRow({ checkout }: Readonly<{ checkout: Checkout }>) {
	const { t } = useLingui();
	const name = folderNameOf(checkout.path);
	const items = (
		<MenuItem onClick={() => copyPath(checkout.path)}>
			<span data-single-line="">{t`Copy the path`}</span>
		</MenuItem>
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

type CheckoutRowProps = { checkout: Checkout; project: Project };

/** A folder of a project that has no instance: its row opens no panel. */
export function CheckoutRow({ checkout, project }: Readonly<CheckoutRowProps>) {
	const { t } = useLingui();
	const { kind, path } = checkout;
	const name = folderNameOf(path);

	if (kind === 'worktree') {
		return <UnregisteredRow checkout={checkout} />;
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
