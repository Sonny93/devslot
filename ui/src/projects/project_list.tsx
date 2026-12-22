import { Trans } from '@lingui/react/macro';

import { emptyListText } from '#instances/displayed.ts';
import { type Selection, instancesOf } from '#instances/instances.ts';
import type { Snapshot } from '#instances/types.ts';
import { groupsOf } from '#projects/groups.ts';
import { projectsOf } from '#projects/inventory.ts';
import { NotConfiguredCard } from '#projects/not_configured_card.tsx';
import { ProjectGroup } from '#projects/project_group.tsx';
import type { Project } from '#projects/types.ts';

type ProjectListProps = {
	snapshot: Snapshot;
	selection: Readonly<Selection>;
	onOpenProject: (path: string) => void;
};

type EmptyListProps = {
	snapshot: Snapshot;
	selection: Readonly<Selection>;
	project: Project | undefined;
};

function EmptyList({ snapshot, selection, project }: Readonly<EmptyListProps>) {
	if (project?.checkouts.length === 0) {
		return (
			<p className="card empty-list">
				<Trans>No worktree for this project.</Trans>
			</p>
		);
	}
	const count = project ? 1 : instancesOf(snapshot.listing).length;
	return <p className="empty-list">{emptyListText(count, selection)}</p>;
}

export function ProjectList({
	snapshot,
	selection,
	onOpenProject,
}: Readonly<ProjectListProps>) {
	const project = projectsOf(snapshot.listing).find(
		(each) => each.path === selection.project
	);
	const groups = groupsOf(snapshot, selection);

	if (groups.length > 0) {
		return groups.map((group) => (
			<ProjectGroup
				key={group.project.path}
				group={group}
				isNamed={selection.project === null}
				onOpenProject={onOpenProject}
			/>
		));
	}
	if (project?.state === 'to_configure') {
		return <NotConfiguredCard project={project} />;
	}
	return (
		<EmptyList snapshot={snapshot} selection={selection} project={project} />
	);
}
