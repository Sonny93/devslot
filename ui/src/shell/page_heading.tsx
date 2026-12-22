import { Trans } from '@lingui/react/macro';
import type { ReactNode } from 'react';

import { StateTag } from '#projects/project_state.tsx';
import type { Project } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';
import type { Heading } from '#shell/summary.ts';

/** Which of the repositories that share a name this page is about. */
function Namesake({ project }: Readonly<{ project: Project }>) {
	const { name, path } = project;

	return (
		<p className="page-summary">
			<Trans>Two repositories are named {name}. This one:</Trans>{' '}
			<span className="mono" data-may-break="path">
				{path}
			</span>
		</p>
	);
}

export function PageHeading({
	machine,
	heading,
	project,
	children,
}: Readonly<{
	machine: string | undefined;
	heading: Heading;
	/** The project of the page, `undefined` on the other pages. */
	project?: Project;
	/** Beside the title. */
	children?: ReactNode;
}>) {
	return (
		<div className="page-heading">
			<p className="breadcrumb">
				{machine && (
					<>
						<span className="mono">{machine}</span>
						<Icon name="chevron" />
					</>
				)}
				<span>{heading.crumb}</span>
			</p>
			<div className="page-title">
				<div className="page-title-text">
					<div className="title-line">
						<h1 className="ellipsis" title={heading.title}>
							{heading.title}
						</h1>
						{project && <StateTag state={project.state} />}
					</div>
					{project?.is_ambiguous && <Namesake project={project} />}
					{heading.summary && <p className="page-summary">{heading.summary}</p>}
				</div>
				{children}
			</div>
		</div>
	);
}
