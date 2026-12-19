import { Trans, useLingui } from '@lingui/react/macro';

import { verbatim } from '#i18n/verbatim.tsx';
import { projectLabel, projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';

type RemovalHeadingProps = { instance: Instance; machine: string };

export function RemovalHeading({
	instance,
	machine: hostName,
}: Readonly<RemovalHeadingProps>) {
	const { t } = useLingui();
	const name = verbatim(instance.name);
	const branch = verbatim(instance.branch ?? t`detached`);
	const machine = verbatim(hostName);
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
					{instance.worktree === true ? (
						<Trans>
							Remove the worktree{' '}
							<span data-may-break="instance-title">{name}</span>?
						</Trans>
					) : (
						<Trans>
							Remove the instance{' '}
							<span data-may-break="instance-title">{name}</span>?
						</Trans>
					)}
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
