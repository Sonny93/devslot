import { Trans, useLingui } from '@lingui/react/macro';

import { formatClock } from '#format.ts';
import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { JournalLines } from '#instances/panel/journal_lines.tsx';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { useJournal } from '#instances/panel/use_journal.ts';
import { useReveal } from '#instances/panel/use_reveal.ts';
import { type LogOutcome, logTextOf } from '#logs/logs.ts';

function JournalBody({
	name,
	journal,
}: Readonly<{ name: string; journal: LogOutcome | undefined }>) {
	if (journal === undefined) {
		return (
			<p className="card card-note">
				<Trans>Reading the log…</Trans>
			</p>
		);
	}
	if (journal.kind === 'error') {
		return <p className="card card-note tone-bad">{journal.message}</p>;
	}
	if (journal.lines.length === 0) {
		return (
			<p className="card card-note">
				<Trans>No output kept for this app.</Trans>
			</p>
		);
	}
	return <JournalLines name={name} lines={journal.lines} />;
}

export function JournalSection({
	name,
	isOpen,
}: Readonly<{ name: string; isOpen: boolean }>) {
	const { t } = useLingui();
	const { journal, readAt, isReading, readAgain } = useJournal(name, isOpen);
	const ref = useReveal(name, 'journal');
	const lines = journal?.kind === 'ready' ? journal.lines : [];
	const readClock = readAt && formatClock(new Date(readAt).toISOString());

	return (
		<PanelSection
			ref={ref}
			title={t`App log`}
			controls={
				<div className="section-controls">
					<button
						type="button"
						className="button button-link"
						aria-disabled={isReading || undefined}
						onClick={readAgain}
					>
						<Trans>Read again</Trans>
						<span className="visually-hidden">{` ${t`(the log)`}`}</span>
					</button>
					{lines.length > 0 && (
						<CopyTextButton text={logTextOf(lines)} subject={t`the log`} />
					)}
				</div>
			}
		>
			<JournalBody name={name} journal={journal} />
			<p className="muted-small">
				{readClock ? `${t`Read at ${readClock}.`} ` : ''}
				<Trans>
					The whole output: <code className="mono">ds logs</code> in the
					worktree.
				</Trans>
			</p>
		</PanelSection>
	);
}

/** devslot did not start this app: it keeps no journal of it. */
export function NoJournalSection({ name }: Readonly<{ name: string }>) {
	const { t } = useLingui();
	const ref = useReveal(name, 'journal');

	return (
		<PanelSection ref={ref} title={t`App log`}>
			<p className="card card-note">
				<Trans>
					devslot does not have its log: the app runs outside devslot.
				</Trans>
			</p>
		</PanelSection>
	);
}
