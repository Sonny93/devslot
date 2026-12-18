import { useLingui } from '@lingui/react/macro';
import { SegmentedControl } from '@minimalstuff/ui';

import { FILTERS, type FilterId } from '#instances/instances.ts';

export function FilterBar({
	filterId,
	onChange,
}: Readonly<{ filterId: FilterId; onChange: (filterId: FilterId) => void }>) {
	const { i18n, t } = useLingui();
	const options = FILTERS.map(({ id, label }) => ({
		value: id,
		label: i18n._(label),
	}));

	return (
		<SegmentedControl
			className="filter-bar"
			legend={t`Filter the instances`}
			hideLegend
			options={options}
			value={filterId}
			onChange={onChange}
		/>
	);
}
