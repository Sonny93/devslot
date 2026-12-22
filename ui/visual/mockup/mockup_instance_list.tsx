import { emptyListText } from '#instances/displayed.ts';
import {
	type Selection,
	instancesOf,
	visibleInstances,
} from '#instances/instances.ts';
import type { Snapshot } from '#instances/types.ts';
import { groupsOf } from '#ui/visual/mockup/groups.ts';
import { type Project, projectsOf } from '#ui/visual/mockup/inventory.ts';
import { NotConfiguredCard } from '#ui/visual/mockup/not_configured_card.tsx';
import { ProjectGroup } from '#ui/visual/mockup/project_group.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type MockupInstanceListProps = {
	snapshot: Snapshot;
	/** Its `project` is the path of a repository, or `null` for all. */
	selection: Selection;
	onOpenProject: (path: string) => void;
};

function EmptyList({
	project,
	selection,
}: Readonly<{ project: Project | undefined; selection: Selection }>) {
	const texts = useTexts();
	const isBare = project?.checkouts.length === 0;

	return isBare ? (
		<p className="card empty-list">{texts.noWorktree}</p>
	) : (
		<p className="empty-list">{emptyListText(1, selection)}</p>
	);
}

export function MockupInstanceList({
	snapshot,
	selection,
	onOpenProject,
}: Readonly<MockupInstanceListProps>) {
	const { listing, machine, read_at: readAt } = snapshot;
	const { filterId, sessionFilterId, query, project: path } = selection;
	const project = projectsOf(listing).find((each) => each.path === path);
	const filtered = visibleInstances(
		instancesOf(listing),
		{ filterId, sessionFilterId, query: '', project: null },
		readAt
	);
	const groups = groupsOf({
		listing,
		filtered,
		projectPath: path,
		query,
		isUnfiltered: filterId === 'all' && sessionFilterId === 'all',
	});

	if (project?.state === 'to_configure' && groups.length === 0) {
		return <NotConfiguredCard project={project} />;
	}
	if (groups.length === 0) {
		return <EmptyList project={project} selection={selection} />;
	}
	return groups.map((group) => (
		<ProjectGroup
			key={group.project.path}
			group={group}
			isNamed={path === null}
			machine={machine}
			onOpenProject={onOpenProject}
		/>
	));
}
