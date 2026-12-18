import { Button, Input, Kbd } from '@minimalstuff/ui';
import type { Ref } from 'react';

import { formatClock, formatShortClock } from '#format.ts';
import { Icon } from '#shell/icons.tsx';
import type { Reading } from '#state/reading.ts';

const SEARCH_LABEL = 'Projet, worktree, branche : chercher';

type HeaderProps = {
	reading: Reading | undefined;
	query: string;
	searchRef: Ref<HTMLInputElement>;
	onQueryChange: (query: string) => void;
	onRefresh: () => void;
	/** Present on narrow screens, where the sidebar is a drawer. */
	onOpenProjects: (() => void) | undefined;
};

function freshnessOf(reading: Reading | undefined) {
	if (reading && reading.failingSince !== null) {
		const since = formatShortClock(reading.failingSince);
		return { tone: 'bad', text: `Sans réponse depuis ${since}` };
	}
	if (reading?.snapshot) {
		const readAt = formatClock(reading.snapshot.read_at);
		return { tone: 'ok', text: `À jour, lu à ${readAt}` };
	}
	return { tone: 'off', text: 'Lecture en cours…' };
}

export function Header({
	reading,
	query,
	searchRef,
	onQueryChange,
	onRefresh,
	onOpenProjects,
}: Readonly<HeaderProps>) {
	const machine = reading?.snapshot?.machine;
	const freshness = freshnessOf(reading);
	const isFailing = Boolean(reading?.failure);

	return (
		<header className="topbar">
			<span className="brand-mark" aria-hidden="true">
				ds
			</span>
			<p className="brand-name">devslot</p>
			{machine && (
				<span className="machine-tag mono ellipsis" title={machine}>
					{machine}
				</span>
			)}
			{onOpenProjects && (
				<Button
					variant="outline"
					color="neutral"
					className="secondary-button"
					aria-haspopup="dialog"
					onClick={onOpenProjects}
				>
					Projets
				</Button>
			)}
			<span className="topbar-spacer" />
			<div className="search">
				<Icon name="search" />
				<Input
					ref={searchRef}
					unstyled
					type="search"
					wrapperClassName="search-field"
					className="search-input"
					aria-label={SEARCH_LABEL}
					placeholder="Projet, worktree, branche"
					value={query}
					onChange={(event) => onQueryChange(event.target.value)}
				/>
				<Kbd>Ctrl K</Kbd>
			</div>
			<span className={`freshness tone-${freshness.tone}`}>
				<Icon name="dot" />
				{freshness.text}
			</span>
			<Button
				variant="outline"
				color="neutral"
				className="secondary-button refresh-button"
				aria-disabled={isFailing}
				onClick={isFailing ? undefined : onRefresh}
			>
				<Icon name="refresh" />
				Actualiser
			</Button>
		</header>
	);
}
