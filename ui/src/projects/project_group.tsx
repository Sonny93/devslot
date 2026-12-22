import { plural } from '@lingui/core/macro';

import { projectLabel } from '#instances/instances.ts';
import { InstanceRow } from '#instances/list/instance_row.tsx';
import type { Instance } from '#instances/types.ts';
import { CheckoutRow } from '#projects/checkout_row.tsx';
import type { Group } from '#projects/groups.ts';
import {
	displayNameOf,
	parentNameOf,
	worktreeCountOf,
} from '#projects/inventory.ts';
import { MoreFolders } from '#projects/more_folders.tsx';
import { StateTag } from '#projects/project_state.tsx';

type ProjectGroupProps = {
	group: Group;
	/** `false` when the page already names the project. */
	isNamed: boolean;
	onOpenProject: (path: string) => void;
};

function mainFirst(left: Instance, right: Instance): number {
	const rank = (instance: Instance) => (instance.worktree === false ? 0 : 1);
	return rank(left) - rank(right) || left.name.localeCompare(right.name);
}

export function ProjectGroup({
	group,
	isNamed,
	onOpenProject,
}: Readonly<ProjectGroupProps>) {
	const { project, instances, rows, others } = group;
	const label = projectLabel(project.name);
	const total = worktreeCountOf([project]);

	return (
		<section className="project-group" aria-label={displayNameOf(project)}>
			{isNamed && (
				<div className="project-heading">
					<h2 className="ellipsis" title={label}>
						{label}
						{project.is_ambiguous && (
							<span className="side-parent"> {parentNameOf(project.path)}</span>
						)}
					</h2>
					<StateTag state={project.state} />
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
						project={project}
					/>
				))}
				{others.length > 0 && (
					<MoreFolders
						projectName={displayNameOf(project)}
						folders={others}
						onOpen={() => onOpenProject(project.path)}
					/>
				)}
			</ul>
		</section>
	);
}
