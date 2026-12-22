import { plural } from '@lingui/core/macro';
import { Trans } from '@lingui/react/macro';

import { SideState } from '#projects/project_state.tsx';
import type { Project } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

type CountersProps = {
	state?: Project['state'];
	running: number;
	total?: number;
};

/** State, running apps, worktrees: in this order, on one line. */
export function Counters({
	state = null,
	running,
	total = 0,
}: Readonly<CountersProps>) {
	return (
		<>
			<SideState state={state} />
			{running > 0 && (
				<span className="side-running tone-ok">
					<Icon name="dot" />
					<span aria-hidden="true">{running}</span>
					<span className="visually-hidden">
						<Trans>{running} running</Trans>{' '}
					</span>
				</span>
			)}
			{total > 0 && (
				<span className="side-total">
					{total}
					<span className="visually-hidden">
						{` ${plural(total, { one: 'worktree', other: 'worktrees' })}`}
					</span>
				</span>
			)}
		</>
	);
}
