import { useLingui } from '@lingui/react/macro';
import { ContextMenu } from '@minimalstuff/ui';

import { InstanceMenu, InstanceMenuItems } from '#actions/instance_menu.tsx';
import { holdFocus } from '#instances/list/hold_focus.ts';
import type { Instance } from '#instances/types.ts';
import { type Checkout, folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { RowContent } from '#ui/visual/mockup/row_content.tsx';

/** What the menu and the removal window read, for a worktree without instance. */
function asInstance(checkout: Checkout, project: string): Instance {
	return {
		name: folderNameOf(checkout.path),
		project,
		path: checkout.path,
		worktree: true,
		branch: checkout.branch,
		sessions: [],
		other_listeners: [],
		ports: [],
		last_activity: null,
		description: null,
		ticket: null,
		app_url: null,
	};
}

type UnregisteredRowProps = { checkout: Checkout; project: string };

export function UnregisteredRow({
	checkout,
	project,
}: Readonly<UnregisteredRowProps>) {
	const { t } = useLingui();
	const instance = asInstance(checkout, project);
	const { name } = instance;

	return (
		<li ref={holdFocus} className="row row-static row-menu">
			<ContextMenu
				aria-label={t`Actions of ${name}`}
				panelClassName="instance-menu"
				items={<InstanceMenuItems instance={instance} />}
			>
				<RowContent
					checkout={checkout}
					heading={name}
					controls={<InstanceMenu instance={instance} />}
				/>
			</ContextMenu>
		</li>
	);
}
