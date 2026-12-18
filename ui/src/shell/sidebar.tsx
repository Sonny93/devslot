import { plural } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';

import { instancesOf, projectLabel } from '#instances/instances.ts';
import type { Listing } from '#instances/types.ts';
import type { PageName } from '#route/fragment.ts';
import { Icon } from '#shell/icons.tsx';
import { LanguageSelect } from '#shell/language_select.tsx';
import {
	projectEntries,
	runningAppCount,
	runningServerCount,
} from '#shell/summary.ts';

export type SidebarProps = {
	listing: Listing | undefined;
	page: PageName;
	project: string | null;
	query: string;
	onSelectProject: (project: string | null) => void;
	onSelectServices: () => void;
	/** The drawer already shows the heading as its title. */
	headingClassName?: string;
};

type EntryProps = {
	label: string;
	total: number;
	running: number;
	isCurrent: boolean;
	onSelect: () => void;
};

function ProjectEntry({
	label,
	total,
	running,
	isCurrent,
	onSelect,
}: Readonly<EntryProps>) {
	return (
		<li>
			<button
				type="button"
				className="side-entry"
				aria-current={isCurrent ? 'page' : undefined}
				onClick={onSelect}
			>
				<span className="side-label ellipsis" title={label}>
					{label}
				</span>
				{running > 0 && (
					<span className="side-running tone-ok">
						<Trans>{running} running</Trans>
					</span>
				)}
				<span className="side-total">
					{total}
					<span className="visually-hidden">
						{` ${plural(total, { one: 'worktree', other: 'worktrees' })}`}
					</span>
				</span>
			</button>
		</li>
	);
}

export function Sidebar({
	listing,
	page,
	project,
	query,
	onSelectProject,
	onSelectServices,
	headingClassName,
}: Readonly<SidebarProps>) {
	const { t } = useLingui();
	const instances = instancesOf(listing);
	const runningServers = runningServerCount(listing);
	const isListPage = page === 'instances';
	const port = listing?.ui?.port;
	const entries = projectEntries(instances, query);
	const isSearchEmpty = query.trim() !== '' && entries.length === 0;

	return (
		<nav className="sidebar" aria-label={t`Projects and pages`}>
			<div className="side-heading">
				<h2 className={headingClassName}>
					<Trans>Projects</Trans>
				</h2>
				<span className="muted-small">
					{plural(instances.length, {
						one: '# worktree',
						other: '# worktrees',
					})}
				</span>
			</div>
			{isSearchEmpty ? (
				<p className="side-empty">
					<Trans>No project matches.</Trans>
				</p>
			) : (
				<ul className="side-list">
					<ProjectEntry
						label={t`All projects`}
						total={instances.length}
						running={runningAppCount(instances)}
						isCurrent={isListPage && project === null}
						onSelect={() => onSelectProject(null)}
					/>
					{entries.map((entry) => (
						<ProjectEntry
							key={entry.name}
							label={projectLabel(entry.name)}
							total={entry.total}
							running={entry.running}
							isCurrent={isListPage && project === entry.name}
							onSelect={() => onSelectProject(entry.name)}
						/>
					))}
				</ul>
			)}
			<div className="side-pages">
				<button
					type="button"
					className="side-entry"
					aria-current={isListPage ? undefined : 'page'}
					onClick={onSelectServices}
				>
					<Icon name="database" />
					<span className="side-label ellipsis">
						<Trans>Services</Trans>
					</span>
					<span className="side-running tone-ok">
						<Trans>{runningServers} running</Trans>
					</span>
				</button>
			</div>
			<div className="side-footer">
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
		</nav>
	);
}
