import { plural } from '@lingui/core/macro';
import { Trans } from '@lingui/react/macro';

import { Icon } from '#shell/icons.tsx';
import type { Project } from '#ui/visual/mockup/inventory.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

function ProjectState({ state }: Readonly<{ state: Project['state'] }>) {
	const texts = useTexts();
	if (state === null) return null;
	return state === 'ready' ? (
		<span className="side-state">{texts.ready}</span>
	) : (
		<span className="side-state tone-warn">{texts.toConfigure}</span>
	);
}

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
			<ProjectState state={state} />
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
