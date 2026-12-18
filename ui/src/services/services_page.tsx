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
			<p className="info-title">Un serveur par image, une base par instance</p>
			<p>
				ds crée un serveur partagé au premier besoin d'une instance et le
				supprime quand plus aucune ne l'utilise. Arrêter une app ne le touche
				jamais.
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
				<p className="card empty-list">Aucun serveur partagé pour l'instant.</p>
			)}
			<OwnServicesCard view={own} />
		</div>
	);
}
