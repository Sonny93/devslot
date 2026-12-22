import { type RefObject, useLayoutEffect } from 'react';

import type { Selection } from '#instances/instances.ts';
import { FilterBar } from '#instances/list/filter_bar.tsx';
import { useCountAnnouncement } from '#page/use_count_announcement.ts';
import { groupsOf, shownCountsOf } from '#projects/groups.ts';
import { hasInstance, projectsOf } from '#projects/inventory.ts';
import { LandingLine } from '#projects/landing_line.tsx';
import { ProjectList } from '#projects/project_list.tsx';
import type { PageName } from '#route/fragment.ts';
import { ServicesPage } from '#services/services_page.tsx';
import { NotAnsweringBanner } from '#shell/not_answering_banner.tsx';
import { PageHeading } from '#shell/page_heading.tsx';
import { headingOf } from '#shell/summary.ts';
import type { Reading } from '#state/reading.ts';

type MainColumnProps = {
	mainRef: RefObject<HTMLElement | null>;
	reading: Reading | undefined;
	page: PageName;
	selection: Selection;
	onFilterChange: (filterId: Selection['filterId']) => void;
	onSessionFilterChange: (id: Selection['sessionFilterId']) => void;
	onOpenProject: (path: string) => void;
	onRetry: () => void;
	announce: (message: string) => void;
};

export function MainColumn({
	mainRef,
	reading,
	page,
	selection,
	onFilterChange,
	onSessionFilterChange,
	onOpenProject,
	onRetry,
	announce,
}: Readonly<MainColumnProps>) {
	const snapshot = reading?.snapshot ?? null;
	const groups = snapshot ? groupsOf(snapshot, selection) : [];
	const isList = page === 'instances';
	const project = isList
		? projectsOf(snapshot?.listing).find(
				(each) => each.path === selection.project
			)
		: undefined;
	const hasFilters = isList && (!project || hasInstance(project));
	const { filterId, sessionFilterId, query } = selection;
	const selectionKey = `${filterId}:${sessionFilterId}:${query}`;
	useCountAnnouncement(shownCountsOf(groups), selectionKey, announce);
	// The column scrolls, not the window: another page starts at its top.
	useLayoutEffect(() => {
		mainRef.current?.scrollTo(0, 0);
	}, [mainRef, page, selection.project]);

	return (
		<main className="content" ref={mainRef} tabIndex={-1}>
			<PageHeading
				machine={snapshot?.machine}
				heading={headingOf(snapshot?.listing, page, selection.project)}
				project={project}
			>
				{project?.last_landing && (
					<LandingLine landing={project.last_landing} />
				)}
				{hasFilters && (
					<FilterBar
						filterId={filterId}
						sessionFilterId={sessionFilterId}
						onChange={onFilterChange}
						onSessionChange={onSessionFilterChange}
					/>
				)}
			</PageHeading>
			{reading?.failure && (
				<NotAnsweringBanner
					failure={reading.failure}
					lastReadAt={snapshot?.read_at}
					onRetry={onRetry}
					fallbackFocusRef={mainRef}
				/>
			)}
			{isList && snapshot && (
				<ProjectList
					snapshot={snapshot}
					selection={selection}
					onOpenProject={onOpenProject}
				/>
			)}
			{!isList && snapshot && <ServicesPage listing={snapshot.listing} />}
		</main>
	);
}
