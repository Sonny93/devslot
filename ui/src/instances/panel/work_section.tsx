import { Trans, useLingui } from '@lingui/react/macro';

import { elapsedMilliseconds, formatDuration } from '#format.ts';
import { sessionTextOf } from '#instances/instance_texts.ts';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { TicketLink } from '#instances/ticket_link.tsx';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';

function TicketValue({ instance }: Readonly<{ instance: Instance }>) {
	const { t } = useLingui();
	const { name, ticket } = instance;
	if (ticket === null) {
		return t({ message: 'none', context: 'masculine' });
	}
	return (
		<span className="value-with-control">
			<span className="mono ellipsis" title={ticket.url}>
				{ticket.url}
			</span>
			<TicketLink name={name} ticket={ticket} label={t`Open`} />
		</span>
	);
}

/** What somebody is doing in this worktree. */
export function WorkSection({ instance }: Readonly<{ instance: Instance }>) {
	const { t } = useLingui();
	const { snapshot } = usePage();
	const idle = formatDuration(
		elapsedMilliseconds(instance.last_activity, snapshot.read_at)
	);

	return (
		<PanelSection title={t`Work in progress`}>
			<div className="card card-body">
				<p>{instance.description ?? t`No description noted.`}</p>
				<dl className="facts">
					<dt>
						<Trans>Session</Trans>
					</dt>
					<dd>{sessionTextOf(instance.sessions)}</dd>
					<dt>
						<Trans>Ticket</Trans>
					</dt>
					<dd>
						<TicketValue instance={instance} />
					</dd>
					<dt>
						<Trans>Activity</Trans>
					</dt>
					<dd>
						{idle
							? t`${idle} ago`
							: t({ message: 'unknown', context: 'feminine' })}
					</dd>
				</dl>
			</div>
		</PanelSection>
	);
}
