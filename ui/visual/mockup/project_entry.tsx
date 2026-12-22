import { Avatar, SidebarButton, useSidebar } from '@minimalstuff/ui';

import type { Instance } from '#instances/types.ts';
import { runningAppCount } from '#shell/summary.ts';
import { Counters } from '#ui/visual/mockup/counters.tsx';
import {
	type Project,
	parentNameOf,
	worktreeCountOf,
} from '#ui/visual/mockup/inventory.ts';

const LEADING_SYMBOLS = /^[^\p{L}\p{N}]+/u;

type ProjectEntryProps = {
	project: Project;
	instances: readonly Instance[];
	isCurrent: boolean;
	onSelect: () => void;
};

export function ProjectEntry({
	project,
	instances,
	isCurrent,
	onSelect,
}: Readonly<ProjectEntryProps>) {
	const { close } = useSidebar();
	const { name, path, state, is_ambiguous: isAmbiguous } = project;
	const parent = isAmbiguous ? parentNameOf(path) : '';
	const avatarName = name.replace(LEADING_SYMBOLS, '') || name;
	const select = () => {
		onSelect();
		close();
	};

	return (
		<SidebarButton
			avatar={<Avatar name={avatarName} decorative size="xs" color="auto" />}
			end={
				<Counters
					state={state}
					running={runningAppCount(instances)}
					total={worktreeCountOf([project])}
				/>
			}
			aria-current={isCurrent ? 'page' : undefined}
			onClick={select}
		>
			<span
				className="side-name ellipsis"
				title={parent ? `${name} ${parent}` : name}
			>
				{name}
				{parent && <span className="side-parent"> {parent}</span>}
			</span>
		</SidebarButton>
	);
}
