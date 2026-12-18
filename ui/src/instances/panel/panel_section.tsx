import { type ReactNode, type Ref, useId } from 'react';

type PanelSectionProps = {
	title: ReactNode;
	/** The controls beside the title. */
	controls?: ReactNode;
	children: ReactNode;
	ref?: Ref<HTMLElement>;
};

/** A titled part of the panel, which can be given the focus. */
export function PanelSection({
	title,
	controls,
	children,
	ref,
}: Readonly<PanelSectionProps>) {
	const titleId = useId();

	return (
		<section
			ref={ref}
			className="panel-section"
			aria-labelledby={titleId}
			tabIndex={-1}
		>
			<div className="panel-section-heading">
				<h3 id={titleId}>{title}</h3>
				{controls}
			</div>
			{children}
		</section>
	);
}
