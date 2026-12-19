import { ModalProvider } from '@minimalstuff/ui';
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
import {
	SERVICES_HASH,
	pageFromHash,
	selectionFromHash,
} from '#route/fragment.ts';
import { useLocationHash } from '#route/use_location_hash.ts';
import { Header } from '#shell/header.tsx';
import { InstancePanel } from '#shell/instance_panel.tsx';
import { ProjectNavigation } from '#shell/project_navigation.tsx';
import type { SidebarProps } from '#shell/sidebar.tsx';
import { bannerMessage } from '#state/reading.ts';
import { useStateQuery } from '#state/use_state_query.ts';

const BASE_TITLE = 'devslot';
const NARROW_QUERY = '(max-width: 767.98px)';
const WIDE_QUERY = '(min-width: 1200px)';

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
	const [isDrawerOpen, setIsDrawerOpen] = useState(false);
	const searchRef = useRef<HTMLInputElement>(null);
	const hash = useLocationHash();
	const [nameAtLoad, setNameAtLoad] = useState(() =>
		selectionFromHash(window.location.hash)
	);
	const shellRef = useRef<HTMLDivElement>(null);
	const mainRef = useRef<HTMLElement>(null);
	const isNarrow = useMediaQuery(NARROW_QUERY);
	const isWide = useMediaQuery(WIDE_QUERY);
	useSearchShortcut(searchRef);
	useDismissToastsOnEscape();
	useScrollKeys(mainRef);
	const { message, announce } = useAnnouncer();
	const selection = { filterId, sessionFilterId, query, project };
	const selectedName = selectionFromHash(hash);
	const page = pageFromHash(hash);
	const listSelection = page === 'services' ? null : selection;
	const { reading, readAgain } = useStateQuery((read) =>
		showsTransition(read, listSelection, selectedName)
	);

	const snapshot = reading?.snapshot ?? null;
	const listing = snapshot?.listing;
	const machine = snapshot?.machine;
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
	useInertBehind(shellRef, Boolean(selected) && !isWide, isNarrow);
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
		setIsDrawerOpen(false);
	};
	const sidebar: SidebarProps = {
		listing,
		page,
		project,
		query,
		onSelectProject: (name) => {
			setProject(name);
			goTo('');
		},
		onSelectServices: () => goTo(SERVICES_HASH),
	};
	const navigation = {
		sidebar,
		isNarrow,
		isDrawerOpen,
		onClose: () => setIsDrawerOpen(false),
	};

	return (
		<PageContext value={pageValue}>
			<div className="shell" ref={shellRef}>
				<Header
					reading={reading}
					query={query}
					searchRef={searchRef}
					onQueryChange={setQuery}
					onRefresh={readAgain}
					onOpenProjects={isNarrow ? () => setIsDrawerOpen(true) : undefined}
				/>
				<div className="shell-body">
					{!isNarrow && <ProjectNavigation {...navigation} />}
					<MainColumn
						mainRef={mainRef}
						reading={reading}
						page={page}
						selection={selection}
						onFilterChange={setFilterId}
						onSessionFilterChange={setSessionFilterId}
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
							returnFocusRef={panel.isFromLoad ? mainRef : switchedReturnFocus}
							onClose={() => goTo('')}
						/>
					)}
				</div>
				{isNarrow && <ProjectNavigation {...navigation} />}
				<output className="visually-hidden">{message}</output>
			</div>
			{/* Under the page context: the removal window reads it. */}
			<ModalProvider />
		</PageContext>
	);
}
