import { pluralize } from '#format.ts';
import { groupByProject, projectOf } from '#instances/instances.ts';
import { InstanceRow } from '#instances/list/instance_row.tsx';
import type { Instance } from '#instances/types.ts';

type ProjectGroupProps = {
	name: string;
	/** Every worktree of the project, shown or not. */
	total: number;
	/** `false` when the page already names the project. */
	isNamed: boolean;
	instances: readonly Instance[];
};

function mainFirst(left: Instance, right: Instance): number {
	const rank = (instance: Instance) => (instance.worktree === false ? 0 : 1);
	return rank(left) - rank(right) || left.name.localeCompare(right.name);
}

function ProjectGroup({
	name,
	total,
	isNamed,
	instances,
}: Readonly<ProjectGroupProps>) {
	return (
		<section className="project-group" aria-label={name}>
			{isNamed && (
				<div className="project-heading">
					<h2 className="ellipsis" title={name}>
						{name}
					</h2>
					<span className="muted-small">
						{pluralize(total, 'worktree', 'worktrees')}
					</span>
				</div>
			)}
			<ul className="card">
				{instances.toSorted(mainFirst).map((instance) => (
					<InstanceRow key={instance.name} instance={instance} />
				))}
			</ul>
		</section>
	);
}

type InstanceListProps = {
	/** The instances of every project, to count the worktrees of each. */
	all: readonly Instance[];
	shown: readonly Instance[];
	isNamed: boolean;
	emptyText: string;
};

export function InstanceList({
	all,
	shown,
	isNamed,
	emptyText,
}: Readonly<InstanceListProps>) {
	if (shown.length === 0) {
		return <p className="card empty-list">{emptyText}</p>;
	}
	return groupByProject(shown).map((group) => (
		<ProjectGroup
			key={group.name}
			name={group.name}
			total={all.filter((each) => projectOf(each) === group.name).length}
			isNamed={isNamed}
			instances={group.instances}
		/>
	));
}
