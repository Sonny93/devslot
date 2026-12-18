import { Trans } from '@lingui/react/macro';

import type { Listing } from '#instances/types.ts';
import { ownServicesOf } from '#services/own_services.ts';
import { OwnServicesCard } from '#services/own_services_card.tsx';
import { ServerCard } from '#services/server_card.tsx';
import { sharedServersOf } from '#services/shared_servers.ts';
import { Icon } from '#shell/icons.tsx';

const SharedRule = () => (
	<div className="info-box">
		<Icon name="info" />
		<div>
			<p className="info-title">
				<Trans>One server per image, one database per instance</Trans>
			</p>
			<p>
				<Trans>
					ds creates a shared server when an instance first needs it and removes
					it when none uses it any more. Stopping an app never touches it.
				</Trans>
			</p>
		</div>
	</div>
);

/** Read-only: the only links open a web interface or an instance. */
export function ServicesPage({ listing }: Readonly<{ listing: Listing }>) {
	const servers = sharedServersOf(listing);
	const own = ownServicesOf(listing);

	return (
		<div className="services">
			<SharedRule />
			{servers.map((server) => (
				<ServerCard key={server.name} server={server} />
			))}
			{servers.length === 0 && (
				<p className="card empty-list">
					<Trans>No shared server for now.</Trans>
				</p>
			)}
			<OwnServicesCard view={own} />
		</div>
	);
}
