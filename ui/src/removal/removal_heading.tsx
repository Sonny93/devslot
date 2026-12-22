import { Trans, useLingui } from '@lingui/react/macro';

import { verbatim } from '#i18n/verbatim.tsx';
import type { RemovalSubject } from '#removal/removal_subject.ts';
import { Icon } from '#shell/icons.tsx';

function Title({ subject }: Readonly<{ subject: RemovalSubject }>) {
	const name = verbatim(subject.name);

	switch (subject.kind) {
		case 'worktree':
			return (
				<Trans>
					Remove the worktree{' '}
					<span data-may-break="instance-title">{name}</span>?
				</Trans>
			);
		case 'leftover':
			return (
				<Trans>
					Remove the leftover{' '}
					<span data-may-break="instance-title">{name}</span>?
				</Trans>
			);
		case 'instance':
			return (
				<Trans>
					Remove the instance{' '}
					<span data-may-break="instance-title">{name}</span>?
				</Trans>
			);
	}
}

type RemovalHeadingProps = { subject: RemovalSubject; machine: string };

/** A leftover has no branch git knows: its path says which folder it is. */
function Details({ subject, machine: hostName }: RemovalHeadingProps) {
	const { t } = useLingui();
	const branch = verbatim(subject.branch ?? t`detached`);
	const machine = verbatim(hostName);
	const project = (
		<span className="removal-project">{subject.projectName}</span>
	);

	if (subject.kind === 'leftover') {
		return (
			<>
				<p className="muted-small">
					<Trans>
						Project {project} on {machine}
					</Trans>
				</p>
				<p className="muted-small mono" data-may-break="path">
					{subject.path}
				</p>
			</>
		);
	}
	return (
		<p className="muted-small">
			<Trans>
				Branch{' '}
				<span className="mono" data-may-break="branch">
					{branch}
				</span>
				, project {project} on {machine}
			</Trans>
		</p>
	);
}

export function RemovalHeading({
	subject,
	machine,
}: Readonly<RemovalHeadingProps>) {
	return (
		<div className="removal-heading">
			<span className="removal-mark">
				<Icon name="trash" />
			</span>
			<div className="removal-title">
				<h2>
					<Title subject={subject} />
				</h2>
				<Details subject={subject} machine={machine} />
			</div>
		</div>
	);
}
