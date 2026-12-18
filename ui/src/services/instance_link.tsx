import { hashForSelection } from '#route/fragment.ts';

/** Opens the panel of the instance. */
export const InstanceLink = ({ name }: Readonly<{ name: string }>) => (
	<a href={hashForSelection(name)} data-may-break="instance-title">
		{name}
	</a>
);
