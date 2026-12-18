import { Drawer } from '@minimalstuff/ui';
import { useEffect, useRef, useState } from 'react';

import { useHeldPanel } from '#hooks/use_held_panel.ts';
import { useInertBehind } from '#hooks/use_inert_behind.ts';
import { useMediaQuery } from '#hooks/use_media_query.ts';
import { useSearchShortcut } from '#hooks/use_search_shortcut.ts';
import { instancesOf } from '#instances/instances.ts';
import {
	SERVICES_HASH,
	pageFromHash,
	selectionFromHash,
} from '#route/fragment.ts';
import { useLocationHash } from '#route/use_location_hash.ts';
import { Header } from '#shell/header.tsx';
import { InstancePanel } from '#shell/instance_panel.tsx';
import { NotAnsweringBanner } from '#shell/not_answering_banner.tsx';
import { PageHeading } from '#shell/page_heading.tsx';
import { Sidebar, type SidebarProps } from '#shell/sidebar.tsx';
import { headingOf } from '#shell/summary.ts';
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
	const { reading, readAgain } = useStateQuery();
	const [query, setQuery] = useState('');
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

	const snapshot = reading?.snapshot;
	const listing = snapshot?.listing;
	const machine = snapshot?.machine;
	const page = pageFromHash(hash);
	const selectedName = selectionFromHash(hash);
	const selected = instancesOf(listing).find(
		(instance) => instance.name === selectedName
	);

	if (nameAtLoad !== null && selectedName !== nameAtLoad) {
		setNameAtLoad(null);
	}
	const panel = useHeldPanel(selected, nameAtLoad !== null);
	useInertBehind(shellRef, Boolean(selected) && !isWide, isNarrow);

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
		onSelectProject: (name) => {
			setProject(name);
			goTo('');
		},
		onSelectServices: () => goTo(SERVICES_HASH),
	};

	return (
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
				{!isNarrow && <Sidebar {...sidebar} />}
				<main className="content" ref={mainRef} tabIndex={-1}>
					<PageHeading
						machine={machine}
						heading={headingOf(listing, page, project)}
					/>
					{reading?.failure && (
						<NotAnsweringBanner
							failure={reading.failure}
							lastReadAt={snapshot?.read_at}
							onRetry={readAgain}
							fallbackFocusRef={mainRef}
						/>
					)}
				</main>
				{panel && (
					<InstancePanel
						instance={panel.instance}
						isOpen={Boolean(selected)}
						hiddenFailure={
							!isWide && reading?.failure
								? bannerMessage(reading.failure, '')
								: ''
						}
						isOverlay={!isWide}
						takesFocus={!panel.isFromLoad}
						returnFocusRef={panel.isFromLoad ? mainRef : undefined}
						onClose={() => goTo('')}
					/>
				)}
			</div>
			<Drawer
				isOpen={isNarrow && isDrawerOpen}
				side="left"
				size="sm"
				title="Projets"
				onClose={() => setIsDrawerOpen(false)}
			>
				<div className="drawer-projects">
					<Sidebar {...sidebar} headingClassName="visually-hidden" />
				</div>
			</Drawer>
		</div>
	);
}
