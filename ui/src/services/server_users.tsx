import { Trans } from '@lingui/react/macro';

import { verbatim } from '#i18n/verbatim.tsx';
import type { SharedServerView } from '#services/shared_servers.ts';
import { UserRow } from '#services/user_row.tsx';

export function ServerUsers({
	server,
}: Readonly<{ server: SharedServerView }>) {
	const { users, usersColumn } = server;
	const name = verbatim(server.name);

	if (users.length === 0) {
		return (
			<p className="card-note muted-small">
				<Trans>No instance uses it.</Trans>
			</p>
		);
	}

	return (
		<table className="service-table">
			<caption className="visually-hidden">
				<Trans>Instances that use {name}</Trans>
			</caption>
			<thead>
				<tr>
					<th scope="col">
						<Trans>Instance</Trans>
					</th>
					<th scope="col">{usersColumn}</th>
					<th scope="col">
						<Trans>App</Trans>
					</th>
				</tr>
			</thead>
			<tbody>
				{users.map(({ instance, details }) => (
					<UserRow key={instance.name} instance={instance} details={details} />
				))}
			</tbody>
		</table>
	);
}
