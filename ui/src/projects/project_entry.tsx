import { Avatar, SidebarButton, useSidebar } from '@minimalstuff/ui';

import { projectLabel } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { parentNameOf, worktreeCountOf } from '#projects/inventory.ts';
import type { Project } from '#projects/types.ts';
import { Counters } from '#shell/counters.tsx';
import { runningAppCount } from '#shell/summary.ts';

const LEADING_SYMBOLS = /^[^\p{L}\p{N}]+/u;

type ProjectEntryProps = {
	project: Project;
	instances: readonly Instance[];
	isCurrent: boolean;
	/** Said once for all of them by the title of the fold. */
	isStateHidden?: boolean;
	onSelect: () => void;
};

export function ProjectEntry({
	project,
	instances,
	isCurrent,
	isStateHidden = false,
	onSelect,
}: Readonly<ProjectEntryProps>) {
	const { close } = useSidebar();
	const label = projectLabel(project.name);
	const parent = project.is_ambiguous ? parentNameOf(project.path) : '';
	const avatarName = label.replace(LEADING_SYMBOLS, '') || label;
	const select = () => {
		onSelect();
		close();
	};

	return (
		<SidebarButton
			avatar={<Avatar name={avatarName} decorative size="xs" color="auto" />}
			end={
				<Counters
					state={isStateHidden ? null : project.state}
					running={runningAppCount(instances)}
					total={worktreeCountOf([project])}
				/>
			}
			aria-current={isCurrent ? 'page' : undefined}
			onClick={select}
		>
			<span
				className="side-name ellipsis"
				title={parent ? `${label} ${parent}` : label}
			>
				{label}
				{parent && <span className="side-parent"> {parent}</span>}
			</span>
		</SidebarButton>
	);
}
