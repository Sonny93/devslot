import { type RefObject, useLayoutEffect } from 'react';

import { shownInstances } from '#instances/displayed.ts';
import type { Selection } from '#instances/instances.ts';
import { FilterBar } from '#instances/list/filter_bar.tsx';
import { useCountAnnouncement } from '#page/use_count_announcement.ts';
import type { PageName } from '#route/fragment.ts';
import { ServicesPage } from '#services/services_page.tsx';
import { NotAnsweringBanner } from '#shell/not_answering_banner.tsx';
import type { Reading } from '#state/reading.ts';
import { hasInstance, projectsOf } from '#ui/visual/mockup/inventory.ts';
import { mockupHeadingOf } from '#ui/visual/mockup/mockup_heading_of.ts';
import { MockupInstanceList } from '#ui/visual/mockup/mockup_instance_list.tsx';
import { MockupPageHeading } from '#ui/visual/mockup/mockup_page_heading.tsx';

type MockupMainColumnProps = {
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

export function MockupMainColumn({
	mainRef,
	reading,
	page,
	selection,
	onFilterChange,
	onSessionFilterChange,
	onOpenProject,
	onRetry,
	announce,
}: Readonly<MockupMainColumnProps>) {
	const snapshot = reading?.snapshot ?? null;
	const isList = page === 'instances';
	const { filterId, sessionFilterId, query } = selection;
	const shown = shownInstances(snapshot, { ...selection, project: null });
	const selectionKey = `${filterId}:${sessionFilterId}:${query}`;
	useCountAnnouncement(shown.length, selectionKey, announce);
	const project = isList
		? projectsOf(snapshot?.listing).find(
				(each) => each.path === selection.project
			)
		: undefined;
	const hasFilters = isList && (!project || hasInstance(project));
	// The column scrolls, not the window: another page starts at its top.
	useLayoutEffect(() => {
		mainRef.current?.scrollTo(0, 0);
	}, [mainRef, page, selection.project]);

	return (
		<main className="content" ref={mainRef} tabIndex={-1}>
			<MockupPageHeading
				machine={snapshot?.machine}
				heading={mockupHeadingOf(snapshot?.listing, page, project)}
				project={project}
			>
				{hasFilters && (
					<FilterBar
						filterId={filterId}
						sessionFilterId={sessionFilterId}
						onChange={onFilterChange}
						onSessionChange={onSessionFilterChange}
					/>
				)}
			</MockupPageHeading>
			{reading?.failure && (
				<NotAnsweringBanner
					failure={reading.failure}
					lastReadAt={snapshot?.read_at}
					onRetry={onRetry}
					fallbackFocusRef={mainRef}
				/>
			)}
			{isList && snapshot && (
				<MockupInstanceList
					snapshot={snapshot}
					selection={selection}
					onOpenProject={onOpenProject}
				/>
			)}
			{!isList && snapshot && <ServicesPage listing={snapshot.listing} />}
		</main>
	);
}
