import { plural } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import { Sidebar, SidebarButton, useSidebar } from '@minimalstuff/ui';

import { instancesOf } from '#instances/instances.ts';
import type { Listing } from '#instances/types.ts';
import type { PageName } from '#route/fragment.ts';
import { Icon } from '#shell/icons.tsx';
import { runningAppCount } from '#shell/summary.ts';
import { Counters } from '#ui/visual/mockup/counters.tsx';
import { projectsOf, worktreeCountOf } from '#ui/visual/mockup/inventory.ts';
import { ProjectEntries } from '#ui/visual/mockup/project_entries.tsx';
import { SideFooter } from '#ui/visual/mockup/side_footer.tsx';

const SIDEBAR_WIDTH = 252;

type MockupSidebarProps = {
	listing: Listing | undefined;
	page: PageName;
	project: string | null;
	query: string;
	onSelectProject: (path: string | null) => void;
};

export function MockupSidebar({
	listing,
	page,
	project,
	query,
	onSelectProject,
}: Readonly<MockupSidebarProps>) {
	const { t } = useLingui();
	const { isOverlay, close } = useSidebar();
	const total = worktreeCountOf(projectsOf(listing));
	const isListPage = page === 'instances';
	const selectAll = () => {
		onSelectProject(null);
		close();
	};

	return (
		<Sidebar
			label={t`Projects`}
			width={SIDEBAR_WIDTH}
			header={
				<div className="side-heading">
					{!isOverlay && (
						<h2>
							<Trans>Projects</Trans>
						</h2>
					)}
					<span className="muted-small">
						{plural(total, {
							one: '# worktree',
							other: '# worktrees',
						})}
					</span>
				</div>
			}
			footer={<SideFooter listing={listing} page={page} />}
		>
			<ProjectEntries
				listing={listing}
				current={isListPage ? project : undefined}
				query={query}
				onSelectProject={onSelectProject}
			>
				<SidebarButton
					icon={<Icon name="layers" />}
					end={
						<Counters
							running={runningAppCount(instancesOf(listing))}
							total={total}
						/>
					}
					aria-current={isListPage && project === null ? 'page' : undefined}
					onClick={selectAll}
				>
					{t`All projects`}
				</SidebarButton>
			</ProjectEntries>
		</Sidebar>
	);
}
