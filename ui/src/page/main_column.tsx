import { type RefObject, useLayoutEffect } from 'react';

import { emptyListText, shownInstances } from '#instances/displayed.ts';
import { type Selection, instancesOf } from '#instances/instances.ts';
import { FilterBar } from '#instances/list/filter_bar.tsx';
import { InstanceList } from '#instances/list/instance_list.tsx';
import { useCountAnnouncement } from '#page/use_count_announcement.ts';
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
	onRetry,
	announce,
}: Readonly<MainColumnProps>) {
	const snapshot = reading?.snapshot ?? null;
	const all = instancesOf(snapshot?.listing);
	const shown = shownInstances(snapshot, selection);
	const isList = page === 'instances';
	const { filterId, sessionFilterId, query } = selection;
	const selectionKey = `${filterId}:${sessionFilterId}:${query}`;
	useCountAnnouncement(shown.length, selectionKey, announce);
	// The column scrolls, not the window: another page starts at its top.
	useLayoutEffect(() => {
		mainRef.current?.scrollTo(0, 0);
	}, [mainRef, page, selection.project]);

	return (
		<main className="content" ref={mainRef} tabIndex={-1}>
			<PageHeading
				machine={snapshot?.machine}
				heading={headingOf(snapshot?.listing, page, selection.project)}
			>
				{isList && (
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
				<InstanceList
					all={all}
					shown={shown}
					isNamed={selection.project === null}
					emptyText={emptyListText(all.length, selection)}
				/>
			)}
			{!isList && snapshot && <ServicesPage listing={snapshot.listing} />}
		</main>
	);
}
