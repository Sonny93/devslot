import type { ReactNode } from 'react';

import { Icon } from '#shell/icons.tsx';
import type { Heading } from '#shell/summary.ts';
import type { Project } from '#ui/visual/mockup/inventory.ts';
import { LandingLine } from '#ui/visual/mockup/landing_line.tsx';
import { StateTag } from '#ui/visual/mockup/state_tag.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type MockupPageHeadingProps = {
	machine: string | undefined;
	heading: Heading;
	/** The project of the page, `undefined` on the other pages. */
	project: Project | undefined;
	/** Beside the title. */
	children?: ReactNode;
};

function Twin({ project }: Readonly<{ project: Project }>) {
	const texts = useTexts();

	return (
		<p className="page-summary">
			{texts.twins(project.name)}{' '}
			<span className="mono" data-may-break="path">
				{project.path}
			</span>
		</p>
	);
}

export function MockupPageHeading({
	machine,
	heading,
	project,
	children,
}: Readonly<MockupPageHeadingProps>) {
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
					{project?.is_ambiguous && <Twin project={project} />}
					{heading.summary && <p className="page-summary">{heading.summary}</p>}
				</div>
				{project?.last_landing && (
					<LandingLine landing={project.last_landing} />
				)}
				{children}
			</div>
		</div>
	);
}
