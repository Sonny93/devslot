import type { RecordedOutcome } from '#actions/action_options.ts';
import { useLastAction } from '#actions/use_action_history.ts';
import { formatShortClock } from '#format.ts';
import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { useReveal } from '#instances/panel/use_reveal.ts';

const TONES: Record<RecordedOutcome['kind'], string> = {
	success: 'tone-ok',
	failure: 'tone-bad',
	busy: 'tone-warn',
	unknown: 'tone-warn',
};

function ActionOutput({ output }: Readonly<{ output: string }>) {
	if (output === '') {
		return <p className="muted-small">Aucune sortie.</p>;
	}
	return (
		<section
			className="log mono"
			aria-label="Sortie de la dernière action"
			// oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- scrolls: the keyboard must reach it
			tabIndex={0}
			data-scroll-container=""
			data-may-break="log"
		>
			<pre>{output}</pre>
		</section>
	);
}

/** The result of the last action, whole, until the page is reloaded. */
export function LastActionSection({ name }: Readonly<{ name: string }>) {
	const outcome = useLastAction(name);
	const ref = useReveal(name, 'last_action');
	if (outcome === null) {
		return null;
	}
	const { kind, message, hint, output, at } = outcome;

	return (
		<PanelSection
			ref={ref}
			title="Dernière action"
			controls={output && <CopyTextButton text={output} subject="la sortie" />}
		>
			<div className="card card-body">
				<p className={TONES[kind]}>{message}</p>
				{hint && <p>{hint}</p>}
				<p className="muted-small">à {formatShortClock(at)}</p>
				<ActionOutput output={output} />
			</div>
		</PanelSection>
	);
}
