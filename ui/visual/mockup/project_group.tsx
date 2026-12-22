import { plural } from '@lingui/core/macro';

import { InstanceRow } from '#instances/list/instance_row.tsx';
import type { Instance } from '#instances/types.ts';
import { CheckoutRow } from '#ui/visual/mockup/checkout_row.tsx';
import type { Group } from '#ui/visual/mockup/groups.ts';
import { parentNameOf, worktreeCountOf } from '#ui/visual/mockup/inventory.ts';
import { MoreFolders } from '#ui/visual/mockup/more_folders.tsx';
import { StateTag } from '#ui/visual/mockup/state_tag.tsx';

type ProjectGroupProps = {
	group: Group;
	/** `false` when the page already names the project. */
	isNamed: boolean;
	machine: string;
	onOpenProject: (path: string) => void;
};

function mainFirst(left: Instance, right: Instance): number {
	const rank = (instance: Instance) => (instance.worktree === false ? 0 : 1);
	return rank(left) - rank(right) || left.name.localeCompare(right.name);
}

export function ProjectGroup({
	group,
	isNamed,
	machine,
	onOpenProject,
}: Readonly<ProjectGroupProps>) {
	const { project, instances, rows, others } = group;
	const { name, path, state } = project;
	const total = worktreeCountOf([project]);

	return (
		<section className="project-group" aria-label={name}>
			{isNamed && (
				<div className="project-heading">
					<h2 className="ellipsis" title={path}>
						{name}
						{project.is_ambiguous && (
							<span className="side-parent"> {parentNameOf(path)}</span>
						)}
					</h2>
					<StateTag state={state} />
					{total > 0 && (
						<span className="muted-small">
							{plural(total, { one: '# worktree', other: '# worktrees' })}
						</span>
					)}
				</div>
			)}
			<ul className="card">
				{instances.toSorted(mainFirst).map((instance) => (
					<InstanceRow key={instance.name} instance={instance} />
				))}
				{rows.map((checkout) => (
					<CheckoutRow
						key={checkout.id}
						checkout={checkout}
						project={name}
						machine={machine}
					/>
				))}
				{others.length > 0 && (
					<MoreFolders folders={others} onOpen={() => onOpenProject(path)} />
				)}
			</ul>
		</section>
	);
}
