import { useId } from 'react';

import { InstanceLink } from '#services/instance_link.tsx';
import { OpenLink } from '#services/open_link.tsx';
import type { OwnServicesView } from '#services/own_services.ts';

function OwnGroup({
	instance,
	services,
}: Readonly<OwnServicesView['groups'][number]>) {
	return (
		<li className="own-row">
			<InstanceLink name={instance.name} />
			<ul className="own-services muted-small">
				{services.map(({ name, facts, openUrl }) => (
					<li key={name} data-may-break="log">
						{name} ({facts})
						{openUrl && (
							<OpenLink name={name} url={openUrl} className="own-open" />
						)}
					</li>
				))}
			</ul>
		</li>
	);
}

export function OwnServicesCard({ view }: Readonly<{ view: OwnServicesView }>) {
	const titleId = useId();
	const { groups, unread } = view;
	const unreadNames = unread.map(({ name }) => name).join(', ');

	return (
		<section className="card" aria-labelledby={titleId}>
			<div className="own-heading">
				<h2 id={titleId}>Services propres à une instance</h2>
				<p className="muted-small">
					Image que devslot ne partage pas, ou instance lancée avec{' '}
					<span className="mono" data-single-line="">
						--isolated
					</span>{' '}
					: ils suivent l'instance et disparaissent avec son worktree.
				</p>
			</div>
			{groups.length > 0 ? (
				<ul>
					{groups.map(({ instance, services }) => (
						<OwnGroup
							key={instance.name}
							instance={instance}
							services={services}
						/>
					))}
				</ul>
			) : (
				<p className="card-note muted-small">Aucun service propre lu.</p>
			)}
			{unreadNames && (
				<p className="card-note muted-small" data-may-break="log">
					Services pas encore lus (au prochain ds up) : {unreadNames}.
				</p>
			)}
		</section>
	);
}
