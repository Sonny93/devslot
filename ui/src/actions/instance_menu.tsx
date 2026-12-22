import { useLingui } from '@lingui/react/macro';
import { Menu, MenuItem } from '@minimalstuff/ui';

import { copyPath } from '#actions/copy_path.ts';
import { type MenuEntry, menuEntriesOf } from '#actions/menu_entries.ts';
import { useInstanceControls } from '#actions/use_instance_controls.ts';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';
import { checkoutOfInstance } from '#projects/inventory.ts';
import { openRemovalWindow } from '#removal/open_removal_window.tsx';
import { subjectOfInstance } from '#removal/removal_subject.ts';
import { Icon } from '#shell/icons.tsx';

/** The entries of an instance, the same in its ⋯ menu and its context menu. */
export function InstanceMenuItems({
	instance,
}: Readonly<{ instance: Instance }>) {
	const { blockedBy, run } = useInstanceControls(instance.name);
	const { snapshot, showSection } = usePage();
	const checkout = checkoutOfInstance(snapshot.listing, instance.name);
	const entries = menuEntriesOf(
		instance,
		blockedBy === null,
		checkout?.kind === 'broken_link'
	);

	const select = ({ id }: MenuEntry) => {
		if (id === 'journal') return showSection(instance.name, 'journal');
		if (id === 'copy_path') return copyPath(instance.path);
		if (id === 'remove') {
			return openRemovalWindow({
				subject: subjectOfInstance(instance),
				machine: snapshot.machine,
				openerSelector: `[data-menu-of="${CSS.escape(instance.name)}"]`,
			});
		}
		run(id);
	};

	return entries.map((entry) => (
		<MenuItem
			key={entry.id}
			disabled={!entry.isEnabled}
			danger={entry.id === 'remove'}
			onClick={() => select(entry)}
		>
			<span data-single-line="">{entry.label}</span>
			{entry.description && (
				<span className="menu-description">{entry.description}</span>
			)}
		</MenuItem>
	));
}

export function InstanceMenu({ instance }: Readonly<{ instance: Instance }>) {
	const { t } = useLingui();
	const { name } = instance;

	return (
		<Menu
			align="end"
			panelClassName="instance-menu"
			trigger={
				<button
					type="button"
					className="button button-ghost button-icon"
					aria-label={t`Other actions for ${name}`}
					data-menu-of={instance.name}
				>
					<Icon name="more" />
				</button>
			}
		>
			<InstanceMenuItems instance={instance} />
		</Menu>
	);
}
