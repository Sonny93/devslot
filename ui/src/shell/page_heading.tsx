import type { ReactNode } from 'react';

import { Icon } from '#shell/icons.tsx';
import type { Heading } from '#shell/summary.ts';

export function PageHeading({
	machine,
	heading,
	children,
}: Readonly<{
	machine: string | undefined;
	heading: Heading;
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
					<h1 className="ellipsis" title={heading.title}>
						{heading.title}
					</h1>
					<p className="page-summary">{heading.summary}</p>
				</div>
				{children}
			</div>
		</div>
	);
}
