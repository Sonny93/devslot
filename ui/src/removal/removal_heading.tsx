import { Trans, useLingui } from '@lingui/react/macro';

import { projectLabel, projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';

type RemovalHeadingProps = { instance: Instance; machine: string };

export function RemovalHeading({
	instance,
	machine,
}: Readonly<RemovalHeadingProps>) {
	const { t } = useLingui();
	const { name } = instance;
	const branch = instance.branch ?? t`detached`;
	const project = (
		<span className="removal-project">{projectLabel(projectOf(instance))}</span>
	);

	return (
		<div className="removal-heading">
			<span className="removal-mark">
				<Icon name="trash" />
			</span>
			<div className="removal-title">
				<h2>
					<Trans>
						Remove the worktree{' '}
						<span data-may-break="instance-title">{name}</span>?
					</Trans>
				</h2>
				<p className="muted-small">
					<Trans>
						Branch{' '}
						<span className="mono" data-may-break="branch">
							{branch}
						</span>
						, project {project} on {machine}
					</Trans>
				</p>
			</div>
		</div>
	);
}
