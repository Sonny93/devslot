import { plural } from '@lingui/core/macro';

import { InstanceMenu } from '#actions/instance_menu.tsx';
import { PrimaryButton } from '#instances/primary_button.tsx';
import type { Instance } from '#instances/types.ts';

function RowPorts({ ports }: Readonly<{ ports: Instance['ports'] }>) {
	const web = ports.find((port) => port.kind === 'web');

	return (
		<div className="row-ports">
			{web && <span className="mono">:{web.port}</span>}
			<span>{plural(ports.length, { one: '# port', other: '# ports' })}</span>
		</div>
	);
}

/** The ports and the controls, on the right of the row. */
export function RowAside({ instance }: Readonly<{ instance: Instance }>) {
	return (
		<div className="row-aside">
			<RowPorts ports={instance.ports} />
			<div className="row-controls">
				<PrimaryButton instance={instance} />
				<InstanceMenu instance={instance} />
			</div>
		</div>
	);
}
