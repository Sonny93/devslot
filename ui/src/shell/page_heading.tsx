import { Icon } from '#shell/icons.tsx';
import type { Heading } from '#shell/summary.ts';

export function PageHeading({
	machine,
	heading,
}: Readonly<{ machine: string | undefined; heading: Heading }>) {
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
			<h1 className="ellipsis" title={heading.title}>
				{heading.title}
			</h1>
			<p className="page-summary">{heading.summary}</p>
		</div>
	);
}
