import { safeLink, ticketDomain } from '#format.ts';
import type { Instance } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';

type TicketLinkProps = {
	name: string;
	ticket: NonNullable<Instance['ticket']>;
	/** The words of the link, the domain of the ticket when absent. */
	label?: string;
};

/** A link only for an `https:` address: anything else stays text. */
export function TicketLink({ name, ticket, label }: Readonly<TicketLinkProps>) {
	const href = safeLink(ticket.url, 'ticket');
	if (href === null) {
		return (
			<span className="ellipsis muted-small" title={ticket.url}>
				{ticket.url}
			</span>
		);
	}
	const domain = ticketDomain(href) ?? href;

	return (
		<a
			className="ticket-link"
			href={href}
			target="_blank"
			rel="noopener noreferrer"
			title={href}
			aria-label={`${label ?? 'Ouvrir'} le ticket de ${name} sur ${domain}`}
		>
			<Icon name="external" />
			{label ?? domain}
		</a>
	);
}
