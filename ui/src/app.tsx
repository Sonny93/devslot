import { ModalProvider, SidebarProvider } from '@minimalstuff/ui';
import { useEffect, useRef, useState } from 'react';

import { useDismissToastsOnEscape } from '#hooks/use_dismiss_toasts_on_escape.ts';
import { useHeldPanel } from '#hooks/use_held_panel.ts';
import { useInertBehind } from '#hooks/use_inert_behind.ts';
import { useMediaQuery } from '#hooks/use_media_query.ts';
import { useScrollKeys } from '#hooks/use_scroll_keys.ts';
import { useSearchShortcut } from '#hooks/use_search_shortcut.ts';
import { useSwitchedReturnFocus } from '#hooks/use_switched_return_focus.ts';
import { showsTransition } from '#instances/displayed.ts';
import {
	type FilterId,
	type SessionFilterId,
	instancesOf,
} from '#instances/instances.ts';
import { MainColumn } from '#page/main_column.tsx';
import { PageContext } from '#page/page_context.ts';
import { useAnnouncer } from '#page/use_announcer.ts';
import { usePageValue } from '#page/use_page_value.ts';
import { projectsOf } from '#projects/inventory.ts';
import { pageFromHash, selectionFromHash } from '#route/fragment.ts';
import { useLocationHash } from '#route/use_location_hash.ts';
import { Header } from '#shell/header.tsx';
import { InstancePanel } from '#shell/instance_panel.tsx';
import { ProjectSidebar } from '#shell/sidebar.tsx';
import { bannerMessage } from '#state/reading.ts';
import { useStateQuery } from '#state/use_state_query.ts';

const BASE_TITLE = 'devslot';
const WIDE_QUERY = '(min-width: 1200px)';

function ignoreOpenChange() {}

function documentTitleOf(machine: string | undefined, isServices: boolean) {
	const title = machine ? `${BASE_TITLE} · ${machine}` : BASE_TITLE;
	return isServices ? `Services · ${title}` : title;
}

export function App() {
	const [query, setQuery] = useState('');
	const [filterId, setFilterId] = useState<FilterId>('all');
	const [sessionFilterId, setSessionFilterId] =
		useState<SessionFilterId>('all');
	const [project, setProject] = useState<string | null>(null);
	const searchRef = useRef<HTMLInputElement>(null);
	const hash = useLocationHash();
	const [nameAtLoad, setNameAtLoad] = useState(() =>
		selectionFromHash(window.location.hash)
	);
	const shellRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const isWide = useMediaQuery(WIDE_QUERY);
	useSearchShortcut(searchRef);
	useDismissToastsOnEscape();
	useScrollKeys(mainRef);
	const { message, announce } = useAnnouncer();
	const selectedName = selectionFromHash(hash);
	const page = pageFromHash(hash);
	const filters = { filterId, sessionFilterId, query };
	const listSelection = page === 'services' ? null : { ...filters, project };
	const { reading, readAgain } = useStateQuery((read) =>
		showsTransition(read, listSelection, selectedName)
	);

	const snapshot = reading?.snapshot ?? null;
	const listing = snapshot?.listing;
	const machine = snapshot?.machine;
	/* A project that left the listing leaves its page too. */
	const isProjectListed = projectsOf(listing).some(
		(each) => each.path === project
	);
	const selection = {
		...filters,
		project: isProjectListed ? project : null,
	};
	const pageValue = usePageValue({
		snapshot,
		isOffline: Boolean(reading?.failure),
		announce,
	});
	const selected = instancesOf(listing).find(
		(instance) => instance.name === selectedName
	);

	if (nameAtLoad !== null && selectedName !== nameAtLoad) {
		setNameAtLoad(null);
	}
	const panel = useHeldPanel(selected, nameAtLoad !== null);
	useInertBehind(shellRef, Boolean(selected) && !isWide);
	const switchedReturnFocus = useSwitchedReturnFocus({
		selectedName,
		shownName: panel?.instance.name,
		page,
		mainRef,
	});

	useEffect(() => {
		document.title = documentTitleOf(machine, page === 'services');
	}, [machine, page]);

	const goTo = (nextHash: string) => {
		window.location.hash = nextHash;
	};
	const selectProject = (path: string | null) => {
		setProject(path);
		goTo('');
	};
	const openProject = (path: string) => {
		selectProject(path);
		mainRef.current?.focus({ preventScroll: true });
	};

	return (
		<PageContext value={pageValue}>
			<SidebarProvider isOpen onOpenChange={ignoreOpenChange}>
				<div className="shell" ref={shellRef}>
					<Header
						reading={reading}
						query={query}
						searchRef={searchRef}
						onQueryChange={setQuery}
						onRefresh={readAgain}
					/>
					<div className="shell-body">
						<ProjectSidebar
							listing={listing}
							page={page}
							project={selection.project}
							query={query}
							onSelectProject={selectProject}
						/>
						<MainColumn
							mainRef={mainRef}
							reading={reading}
							page={page}
							selection={selection}
							onFilterChange={setFilterId}
							onSessionFilterChange={setSessionFilterId}
							onOpenProject={openProject}
							onRetry={readAgain}
							announce={announce}
						/>
						{panel && (
							<InstancePanel
								key={panel.instance.name}
								instance={panel.instance}
								isOpen={Boolean(selected)}
								hiddenFailure={
									!isWide && reading?.failure
										? bannerMessage(reading.failure, '')
										: ''
								}
								isOverlay={!isWide}
								takesFocus={!panel.isFromLoad}
								returnFocusRef={
									panel.isFromLoad ? mainRef : switchedReturnFocus
								}
								onClose={() => goTo('')}
							/>
						)}
					</div>
					<output className="visually-hidden">{message}</output>
				</div>
			</SidebarProvider>
			{/* Under the page context: the removal window reads it. */}
			<ModalProvider />
		</PageContext>
	);
}
