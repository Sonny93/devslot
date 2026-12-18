import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { statusLineOf } from '#instances/instance_texts.ts';
import { StatusPill } from '#instances/status_pill.tsx';
import { usePage } from '#page/page_context.ts';
import { InstanceLink } from '#services/instance_link.tsx';
import type { ServerUser } from '#services/shared_servers.ts';

export function UserRow({ instance, details }: Readonly<ServerUser>) {
	const { snapshot } = usePage();
	const { pendingLabel } = useInstanceControls(instance.name);
	const status = statusLineOf(instance, snapshot.read_at, pendingLabel);

	return (
		<tr>
			<th scope="row">
				<InstanceLink name={instance.name} />
			</th>
			<td className="mono" data-may-break="database">
				{details.join(', ')}
			</td>
			<td>
				<StatusPill kind={status.kind} text={status.text} />
			</td>
		</tr>
	);
}
