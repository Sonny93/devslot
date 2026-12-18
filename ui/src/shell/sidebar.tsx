import { pluralize } from '#format.ts';
import { instancesOf } from '#instances/instances.ts';
import type { Listing } from '#instances/types.ts';
import type { PageName } from '#route/fragment.ts';
import { Icon } from '#shell/icons.tsx';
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
					<span className="side-running tone-ok">{running} en marche</span>
				)}
				<span className="side-total">
					{total}
					<span className="visually-hidden">
						{total > 1 ? ' worktrees' : ' worktree'}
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
	const instances = instancesOf(listing);
	const isListPage = page === 'instances';
	const port = listing?.ui?.port;
	const entries = projectEntries(instances, query);
	const isSearchEmpty = query.trim() !== '' && entries.length === 0;

	return (
		<nav className="sidebar" aria-label="Projets et pages">
			<div className="side-heading">
				<h2 className={headingClassName}>Projets</h2>
				<span className="muted-small">
					{pluralize(instances.length, 'worktree', 'worktrees')}
				</span>
			</div>
			{isSearchEmpty ? (
				<p className="side-empty">Aucun projet ne correspond.</p>
			) : (
				<ul className="side-list">
					<ProjectEntry
						label="Tous les projets"
						total={instances.length}
						running={runningAppCount(instances)}
						isCurrent={isListPage && project === null}
						onSelect={() => onSelectProject(null)}
					/>
					{entries.map((entry) => (
						<ProjectEntry
							key={entry.name}
							label={entry.name}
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
					<span className="side-label ellipsis">Services</span>
					<span className="side-running tone-ok">
						{runningServerCount(listing)} en marche
					</span>
				</button>
			</div>
			{port !== undefined && (
				<div className="side-note">
					<p>
						<span className="mono">ds ui</span> écoute sur{' '}
						<span className="mono">127.0.0.1:{port}</span>, jamais sur le
						réseau.
					</p>
					<p>
						L’arrêter : <span className="mono">ds ui stop</span>
					</p>
				</div>
			)}
		</nav>
	);
}
