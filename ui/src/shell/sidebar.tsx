import { plural } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import {
	Avatar,
	Sidebar,
	SidebarButton,
	SidebarLink,
	useSidebar,
} from '@minimalstuff/ui';
import type { ReactElement, ReactNode } from 'react';

import { instancesOf, projectLabel } from '#instances/instances.ts';
import type { Listing } from '#instances/types.ts';
import { type PageName, SERVICES_HASH } from '#route/fragment.ts';
import { Icon } from '#shell/icons.tsx';
import { LanguageSelect } from '#shell/language_select.tsx';
import {
	projectEntries,
	runningAppCount,
	runningServerCount,
} from '#shell/summary.ts';

const SIDEBAR_WIDTH = 252;
const LEADING_SYMBOLS = /^[^\p{L}\p{N}]+/u;

export type ProjectSidebarProps = {
	listing: Listing | undefined;
	page: PageName;
	project: string | null;
	query: string;
	onSelectProject: (project: string | null) => void;
};

type CountersProps = {
	running: number;
	total?: number;
};

function Counters({ running, total }: Readonly<CountersProps>) {
	return (
		<>
			{running > 0 && (
				<span className="side-running tone-ok">
					<Icon name="dot" />
					<span aria-hidden="true">{running}</span>
					<span className="visually-hidden">
						<Trans>{running} running</Trans>{' '}
					</span>
				</span>
			)}
			{total !== undefined && (
				<span className="side-total">
					{total}
					<span className="visually-hidden">
						{` ${plural(total, { one: 'worktree', other: 'worktrees' })}`}
					</span>
				</span>
			)}
		</>
	);
}

type Graphic =
	| { icon: ReactElement; avatar?: never }
	| { avatar: ReactNode; icon?: never };

type ProjectEntryProps = {
	label: string;
	graphic: Graphic;
	total: number;
	running: number;
	isCurrent: boolean;
	onSelect: () => void;
};

function ProjectEntry({
	label,
	graphic,
	total,
	running,
	isCurrent,
	onSelect,
}: Readonly<ProjectEntryProps>) {
	const { close } = useSidebar();
	const select = () => {
		onSelect();
		close();
	};

	return (
		<SidebarButton
			{...graphic}
			end={<Counters running={running} total={total} />}
			aria-current={isCurrent ? 'page' : undefined}
			onClick={select}
		>
			{label}
		</SidebarButton>
	);
}

function Monogram({ label }: Readonly<{ label: string }>) {
	const name = label.replace(LEADING_SYMBOLS, '') || label;
	return <Avatar name={name} decorative size="xs" color="auto" />;
}

export function ProjectSidebar({
	listing,
	page,
	project,
	query,
	onSelectProject,
}: Readonly<ProjectSidebarProps>) {
	const { t } = useLingui();
	const { isOverlay } = useSidebar();
	const instances = instancesOf(listing);
	const isListPage = page === 'instances';
	const port = listing?.ui?.port;
	const entries = projectEntries(instances, query);
	const isSearchEmpty = query.trim() !== '' && entries.length === 0;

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
						{plural(instances.length, {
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
			{isSearchEmpty ? (
				<p className="side-empty">
					<Trans>No project matches.</Trans>
				</p>
			) : (
				<>
					<ProjectEntry
						label={t`All projects`}
						graphic={{ icon: <Icon name="layers" /> }}
						total={instances.length}
						running={runningAppCount(instances)}
						isCurrent={isListPage && project === null}
						onSelect={() => onSelectProject(null)}
					/>
					{entries.map((entry) => {
						const label = projectLabel(entry.name);
						return (
							<ProjectEntry
								key={entry.name}
								label={label}
								graphic={{ avatar: <Monogram label={label} /> }}
								total={entry.total}
								running={entry.running}
								isCurrent={isListPage && project === entry.name}
								onSelect={() => onSelectProject(entry.name)}
							/>
						);
					})}
				</>
			)}
		</Sidebar>
	);
}
