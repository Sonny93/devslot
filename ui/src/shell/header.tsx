import { t } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';
import {
	AppBar,
	Badge,
	Button,
	Input,
	Kbd,
	SidebarToggle,
	useSidebar,
} from '@minimalstuff/ui';
import type { Ref } from 'react';

import { formatClock, formatShortClock } from '#format.ts';
import { Icon } from '#shell/icons.tsx';
import type { Reading } from '#state/reading.ts';

type HeaderProps = {
	reading: Reading | undefined;
	query: string;
	searchRef: Ref<HTMLInputElement>;
	onQueryChange: (query: string) => void;
	onRefresh: () => void;
};

function freshnessOf(reading: Reading | undefined) {
	if (reading && reading.failingSince !== null) {
		const since = formatShortClock(reading.failingSince);
		return { tone: 'bad', text: t`No answer since ${since}` };
	}
	if (reading?.snapshot) {
		const readAt = formatClock(reading.snapshot.read_at);
		return { tone: 'ok', text: t`Up to date, read at ${readAt}` };
	}
	return { tone: 'off', text: t`Reading…` };
}

export function Header({
	reading,
	query,
	searchRef,
	onQueryChange,
	onRefresh,
}: Readonly<HeaderProps>) {
	const { t } = useLingui();
	const { isOverlay } = useSidebar();
	const machine = reading?.snapshot?.machine;
	const freshness = freshnessOf(reading);
	const isFailing = Boolean(reading?.failure);

	return (
		<AppBar
			size="md"
			stackBelow="md"
			start={
				<div className="header-start">
					{isOverlay && <SidebarToggle />}
					<span className="brand-mark" aria-hidden="true">
						ds
					</span>
					<p className="brand-name">devslot</p>
					{machine && (
						<Badge
							color="neutral"
							variant="subtle"
							className="machine-tag mono"
							title={machine}
						>
							{machine}
						</Badge>
					)}
				</div>
			}
			title={
				<Input
					ref={searchRef}
					type="search"
					wrapperClassName="search-field"
					startIcon={<Icon name="search" />}
					end={<Kbd>Ctrl K</Kbd>}
					aria-label={t`Project, worktree, branch: search`}
					aria-keyshortcuts="Control+K"
					placeholder={t`Project, worktree, branch`}
					value={query}
					onChange={(event) => onQueryChange(event.target.value)}
				/>
			}
			end={
				<div className="header-end">
					<span className={`freshness tone-${freshness.tone}`}>
						<Icon name="dot" />
						{freshness.text}
					</span>
					<Button
						variant="outline"
						color="neutral"
						className="refresh-button"
						aria-disabled={isFailing}
						onClick={isFailing ? undefined : onRefresh}
					>
						<Icon name="refresh" />
						<Trans>Refresh</Trans>
					</Button>
				</div>
			}
		/>
	);
}
