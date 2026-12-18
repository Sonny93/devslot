import { Trans } from '@lingui/react/macro';

import { inactiveDays, isInactive } from '#instances/instances.ts';
import { useRowSelection } from '#instances/list/use_row_selection.ts';
import { TicketLink } from '#instances/ticket_link.tsx';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';

/** The name, which opens the panel, and what sets the worktree apart. */
export function RowHeading({ instance }: Readonly<{ instance: Instance }>) {
	const { snapshot } = usePage();
	const { isSelected, toggle } = useRowSelection(instance.name);
	const readAt = snapshot.read_at;
	const days = inactiveDays(instance, readAt);

	return (
		<div className="row-heading">
			<button
				type="button"
				className="row-name ellipsis"
				title={instance.name}
				aria-expanded={isSelected}
				data-row-name={instance.name}
				data-single-line=""
				onClick={toggle}
			>
				{instance.name}
			</button>
			{instance.worktree === false && (
				<span className="tag">
					<Trans>main</Trans>
				</span>
			)}
			{isInactive(instance, readAt) && (
				<span className="tag tag-idle">
					<Trans>inactive for {days} d</Trans>
				</span>
			)}
			{instance.ticket && (
				<TicketLink name={instance.name} ticket={instance.ticket} />
			)}
		</div>
	);
}
