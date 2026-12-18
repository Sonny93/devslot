import { t } from '@lingui/core/macro';

import type { Instance } from '#instances/types.ts';

type Port = Instance['ports'][number];

function targetOf({ shared, service, url }: Port): string {
	if (shared) {
		const { server, database } = shared;
		return database
			? t`${server} shared, database ${database}`
			: t`${server} shared`;
	}
	return url ?? service ?? '';
}

export function PortList({ ports }: Readonly<{ ports: readonly Port[] }>) {
	return (
		<ul className="card port-list">
			{ports.map((port) => (
				<li key={port.var}>
					<p className="port-line">
						<span className="mono">{port.port}</span>
						<span className="mono muted-small">{port.var}</span>
					</p>
					<p className="mono muted-small" data-may-break="port-target">
						{targetOf(port)}
					</p>
				</li>
			))}
		</ul>
	);
}
