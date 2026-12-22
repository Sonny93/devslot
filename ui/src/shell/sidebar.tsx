import { plural } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import {
	Sidebar,
	SidebarButton,
	SidebarLink,
	useSidebar,
} from '@minimalstuff/ui';

import { instancesOf } from '#instances/instances.ts';
import type { Listing } from '#instances/types.ts';
import { projectsOf, worktreeCountOf } from '#projects/inventory.ts';
import { ProjectEntries } from '#projects/project_entries.tsx';
import { ProjectsHelp } from '#projects/projects_help.tsx';
import { type PageName, SERVICES_HASH } from '#route/fragment.ts';
import { Counters } from '#shell/counters.tsx';
import { Icon } from '#shell/icons.tsx';
import { LanguageSelect } from '#shell/language_select.tsx';
import { runningAppCount, runningServerCount } from '#shell/summary.ts';

const SIDEBAR_WIDTH = 252;

export type ProjectSidebarProps = {
	listing: Listing | undefined;
	page: PageName;
	/** The path of the project whose page is shown, `null` for all. */
	project: string | null;
	query: string;
	onSelectProject: (path: string | null) => void;
};

export function ProjectSidebar({
	listing,
	page,
	project,
	query,
	onSelectProject,
}: Readonly<ProjectSidebarProps>) {
	const { t } = useLingui();
	const { isOverlay, close } = useSidebar();
	const total = worktreeCountOf(projectsOf(listing));
	const isListPage = page === 'instances';
	const port = listing?.ui?.port;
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
					<div className="side-title">
						{!isOverlay && (
							<h2>
								<Trans>Projects</Trans>
							</h2>
						)}
						<ProjectsHelp />
					</div>
					<span className="muted-small">
						{plural(total, {
							one: '# worktree',
							other: '# worktrees',
						})}
					</span>
				</div>
			}
			footer={
				<div className="side-footer">
					<div className={isOverlay ? 'side-drawer-rule' : undefined}>
						<SidebarLink
							href={SERVICES_HASH}
							icon={<Icon name="database" />}
							end={<Counters running={runningServerCount(listing)} />}
							aria-current={isListPage ? undefined : 'page'}
						>
							<Trans>Services</Trans>
						</SidebarLink>
					</div>
					<LanguageSelect />
					{port !== undefined && (
						<div className="side-note">
							<p>
								<Trans>
									<span className="mono">ds ui</span> listens on{' '}
									<span className="mono">127.0.0.1:{port}</span>, never on the
									network.
								</Trans>
							</p>
							<p>
								<Trans>
									To stop it: <span className="mono">ds ui stop</span>
								</Trans>
							</p>
						</div>
					)}
				</div>
			}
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
