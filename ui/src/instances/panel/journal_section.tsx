import { formatClock } from '#format.ts';
import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { JournalLines } from '#instances/panel/journal_lines.tsx';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { useJournal } from '#instances/panel/use_journal.ts';
import { useReveal } from '#instances/panel/use_reveal.ts';
import { type LogOutcome, logTextOf } from '#logs/logs.ts';

const TITLE = "Journal de l'app";

function JournalBody({
	name,
	journal,
}: Readonly<{ name: string; journal: LogOutcome | undefined }>) {
	if (journal === undefined) {
		return <p className="card card-note">Lecture du journal…</p>;
	}
	if (journal.kind === 'error') {
		return <p className="card card-note tone-bad">{journal.message}</p>;
	}
	if (journal.lines.length === 0) {
		return (
			<p className="card card-note">Aucune sortie gardée pour cette app.</p>
		);
	}
	return <JournalLines name={name} lines={journal.lines} />;
}

export function JournalSection({
	name,
	isOpen,
}: Readonly<{ name: string; isOpen: boolean }>) {
	const { journal, readAt, isReading, readAgain } = useJournal(name, isOpen);
	const ref = useReveal(name, 'journal');
	const lines = journal?.kind === 'ready' ? journal.lines : [];
	const readClock = readAt && formatClock(new Date(readAt).toISOString());

	return (
		<PanelSection
			ref={ref}
			title={TITLE}
			controls={
				<div className="section-controls">
					<button
						type="button"
						className="button button-link"
						aria-disabled={isReading || undefined}
						onClick={readAgain}
					>
						Relire<span className="visually-hidden"> le journal</span>
					</button>
					{lines.length > 0 && (
						<CopyTextButton text={logTextOf(lines)} subject="le journal" />
					)}
				</div>
			}
		>
			<JournalBody name={name} journal={journal} />
			<p className="muted-small">
				{readClock ? `Lu à ${readClock}. ` : ''}La sortie complète :{' '}
				<code className="mono">ds logs</code> dans le worktree.
			</p>
		</PanelSection>
	);
}

/** devslot did not start this app: it keeps no journal of it. */
export function NoJournalSection({ name }: Readonly<{ name: string }>) {
	const ref = useReveal(name, 'journal');

	return (
		<PanelSection ref={ref} title={TITLE}>
			<p className="card card-note">
				devslot n'a pas son journal : l'app tourne hors de devslot.
			</p>
		</PanelSection>
	);
}
