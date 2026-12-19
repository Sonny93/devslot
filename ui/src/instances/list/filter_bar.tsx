import { useLingui } from '@lingui/react/macro';
import { SegmentedControl } from '@minimalstuff/ui';

import {
	FILTERS,
	type FilterId,
	SESSION_FILTERS,
	type SessionFilterId,
} from '#instances/instances.ts';

type FilterBarProps = {
	filterId: FilterId;
	sessionFilterId: SessionFilterId;
	onChange: (filterId: FilterId) => void;
	onSessionChange: (sessionFilterId: SessionFilterId) => void;
};

/**
 * An inactive worktree has no session: each of these two choices disables the
 * other, so that nothing changes a value on its own.
 */
export function FilterBar({
	filterId,
	sessionFilterId,
	onChange,
	onSessionChange,
}: Readonly<FilterBarProps>) {
	const { i18n, t } = useLingui();
	const activityOptions = FILTERS.map(({ id, label }) => ({
		value: id,
		label: i18n._(label),
		disabled: id === 'inactive' && sessionFilterId === 'with',
	}));
	const sessionOptions = SESSION_FILTERS.map(({ id, label }) => ({
		value: id,
		label: i18n._(label),
		disabled: id === 'with' && filterId === 'inactive',
	}));

	return (
		<div className="filter-bars">
			<SegmentedControl
				className="filter-bar"
				legend={t`Activity`}
				options={activityOptions}
				value={filterId}
				onChange={onChange}
			/>
			<SegmentedControl
				className="filter-bar"
				legend={t`Sessions`}
				options={sessionOptions}
				value={sessionFilterId}
				onChange={onSessionChange}
			/>
		</div>
	);
}
