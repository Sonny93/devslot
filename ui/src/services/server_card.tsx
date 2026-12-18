import { useId } from 'react';

import { ServerHeading } from '#services/server_heading.tsx';
import { ServerUsers } from '#services/server_users.tsx';
import type { SharedServerView } from '#services/shared_servers.ts';

export function ServerCard({ server }: Readonly<{ server: SharedServerView }>) {
	const titleId = useId();

	return (
		<section className="card" aria-labelledby={titleId}>
			<ServerHeading server={server} titleId={titleId} />
			<ServerUsers server={server} />
			{server.footnote && (
				<p className="card-note muted-small">{server.footnote}</p>
			)}
		</section>
	);
}
