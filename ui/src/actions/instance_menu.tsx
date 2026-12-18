import { Menu, MenuItem } from '@minimalstuff/ui';

import { copyPath } from '#actions/copy_path.ts';
import { type MenuEntry, menuEntriesOf } from '#actions/menu_entries.ts';
import { useInstanceControls } from '#actions/use_instance_controls.ts';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';
import { Icon } from '#shell/icons.tsx';

export function InstanceMenu({ instance }: Readonly<{ instance: Instance }>) {
	const { blockedBy, run } = useInstanceControls(instance.name);
	const { showSection } = usePage();
	const entries = menuEntriesOf(instance, blockedBy === null);

	const select = ({ id }: MenuEntry) => {
		if (id === 'journal') return showSection(instance.name, 'journal');
		if (id === 'copy_path') return copyPath(instance.path);
		/* The removal dialog is not built yet. */
		if (id === 'remove') return;
		run(id);
	};

	return (
		<Menu
			align="end"
			panelClassName="instance-menu"
			trigger={
				<button
					type="button"
					className="button button-ghost button-icon"
					aria-label={`Autres actions pour ${instance.name}`}
				>
					<Icon name="more" />
				</button>
			}
		>
			{entries.map((entry) => (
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
			))}
		</Menu>
	);
}
