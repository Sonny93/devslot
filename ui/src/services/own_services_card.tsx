import { Trans } from '@lingui/react/macro';
import { useId } from 'react';

import { verbatim } from '#i18n/verbatim.tsx';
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
	const unreadList = unread.map(({ name }) => name).join(', ');
	const unreadNames = verbatim(unreadList);

	return (
		<section className="card" aria-labelledby={titleId}>
			<div className="own-heading">
				<h2 id={titleId}>
					<Trans>Services of a single instance</Trans>
				</h2>
				<p className="muted-small">
					<Trans>
						An image devslot does not share, or an instance started with{' '}
						<span className="mono" data-single-line="">
							--isolated
						</span>
						: they follow the instance and go away with its worktree.
					</Trans>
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
				<p className="card-note muted-small">
					<Trans>No service of its own read.</Trans>
				</p>
			)}
			{unreadList && (
				<p className="card-note muted-small" data-may-break="log">
					<Trans>
						Services not read yet (at the next ds up): {unreadNames}.
					</Trans>
				</p>
			)}
		</section>
	);
}
