import type { SharedServerView } from '#services/shared_servers.ts';
import { UserRow } from '#services/user_row.tsx';

export function ServerUsers({
	server,
}: Readonly<{ server: SharedServerView }>) {
	const { name, users, usersColumn } = server;

	if (users.length === 0) {
		return (
			<p className="card-note muted-small">Aucune instance ne l'utilise.</p>
		);
	}

	return (
		<table className="service-table">
			<caption className="visually-hidden">
				Instances qui utilisent {name}
			</caption>
			<thead>
				<tr>
					<th scope="col">Instance</th>
					<th scope="col">{usersColumn}</th>
					<th scope="col">App</th>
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
