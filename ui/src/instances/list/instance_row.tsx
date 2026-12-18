import type { MouseEvent } from 'react';

import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { holdFocus } from '#instances/list/hold_focus.ts';
import { RowAside } from '#instances/list/row_aside.tsx';
import { RowHeading } from '#instances/list/row_heading.tsx';
import { RowNotes } from '#instances/list/row_notes.tsx';
import { RowStatus } from '#instances/list/row_status.tsx';
import { useRowSelection } from '#instances/list/use_row_selection.ts';
import type { Instance } from '#instances/types.ts';

export function InstanceRow({ instance }: Readonly<{ instance: Instance }>) {
	const { isSelected, toggle } = useRowSelection(instance.name);
	const { blockedBy } = useInstanceControls(instance.name);
	const { description } = instance;
	/* A click on the row is a shortcut to the button of the name. The menu is
	   drawn elsewhere in the document but its events still pass here. */
	const handleClick = (event: MouseEvent<HTMLLIElement>) => {
		const target = event.target as Element;
		const isOwn = event.currentTarget.contains(target);
		if (isOwn && !target.closest('button, a')) toggle();
	};

	return (
		/* The name is the button of this action for the keyboard. */
		// oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-noninteractive-element-interactions
		<li
			ref={holdFocus}
			className="row"
			data-selected={isSelected || undefined}
			aria-busy={blockedBy === 'busy' || undefined}
			onClick={handleClick}
		>
			<div className="row-top">
				<div className="row-main">
					<RowHeading instance={instance} />
					{description && (
						<p className="row-description ellipsis" title={description}>
							{description}
						</p>
					)}
					<RowStatus instance={instance} />
				</div>
				<RowAside instance={instance} />
			</div>
			<RowNotes instance={instance} />
		</li>
	);
}
