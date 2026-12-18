import { elapsedMilliseconds, formatDuration } from '#format.ts';
import { sessionTextOf } from '#instances/instance_texts.ts';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { TicketLink } from '#instances/ticket_link.tsx';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';

function TicketValue({ instance }: Readonly<{ instance: Instance }>) {
	const { name, ticket } = instance;
	if (ticket === null) {
		return 'aucun';
	}
	return (
		<span className="value-with-control">
			<span className="mono ellipsis" title={ticket.url}>
				{ticket.url}
			</span>
			<TicketLink name={name} ticket={ticket} label="Ouvrir" />
		</span>
	);
}

/** What somebody is doing in this worktree. */
export function WorkSection({ instance }: Readonly<{ instance: Instance }>) {
	const { snapshot } = usePage();
	const idle = formatDuration(
		elapsedMilliseconds(instance.last_activity, snapshot.read_at)
	);

	return (
		<PanelSection title="Travail en cours">
			<div className="card card-body">
				<p>{instance.description ?? 'Aucune description notée.'}</p>
				<dl className="facts">
					<dt>Session</dt>
					<dd>{sessionTextOf(instance.sessions)}</dd>
					<dt>Ticket</dt>
					<dd>
						<TicketValue instance={instance} />
					</dd>
					<dt>Activité</dt>
					<dd>{idle ? `il y a ${idle}` : 'inconnue'}</dd>
				</dl>
			</div>
		</PanelSection>
	);
}
