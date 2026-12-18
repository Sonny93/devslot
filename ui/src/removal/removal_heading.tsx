import { projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';

type RemovalHeadingProps = { instance: Instance; machine: string };

export const RemovalHeading = ({
	instance,
	machine,
}: Readonly<RemovalHeadingProps>) => (
	<header className="removal-heading">
		<span className="removal-mark">
			<Icon name="trash" />
		</span>
		<div className="removal-title">
			<h2>
				Supprimer le worktree{' '}
				<span data-may-break="instance-title">{instance.name}</span> ?
			</h2>
			<p className="muted-small">
				Branche{' '}
				<span className="mono" data-may-break="branch">
					{instance.branch ?? 'détachée'}
				</span>
				, projet {projectOf(instance)} sur {machine}
			</p>
		</div>
	</header>
);
