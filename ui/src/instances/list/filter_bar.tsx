import { SegmentedControl } from '@minimalstuff/ui';

import { FILTERS, type FilterId } from '#instances/instances.ts';

const OPTIONS = FILTERS.map(({ id, label }) => ({ value: id, label }));

export function FilterBar({
	filterId,
	onChange,
}: Readonly<{ filterId: FilterId; onChange: (filterId: FilterId) => void }>) {
	return (
		<SegmentedControl
			className="filter-bar"
			legend="Filtrer les instances"
			hideLegend
			options={OPTIONS}
			value={filterId}
			onChange={onChange}
		/>
	);
}
