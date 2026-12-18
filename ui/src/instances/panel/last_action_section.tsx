import { Trans, useLingui } from '@lingui/react/macro';

import type { Outcome } from '#actions/outcome.ts';
import { useLastAction } from '#actions/use_action_history.ts';
import { formatShortClock } from '#format.ts';
import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { useReveal } from '#instances/panel/use_reveal.ts';

const TONES: Record<Outcome['kind'], string> = {
	success: 'tone-ok',
	failure: 'tone-bad',
	busy: 'tone-warn',
	unknown: 'tone-warn',
};

function ActionOutput({ output }: Readonly<{ output: string }>) {
	const { t } = useLingui();
	if (output === '') {
		return (
			<p className="muted-small">
				<Trans>No output.</Trans>
			</p>
		);
	}
	return (
		<section
			className="log mono"
			aria-label={t`Output of the last action`}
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
	const { t } = useLingui();
	const recorded = useLastAction(name);
	const ref = useReveal(name, 'last_action');
	if (recorded === null) {
		return null;
	}
	const { kind, message, hint, output } = recorded.outcomeNow();
	const clock = formatShortClock(recorded.at);

	return (
		<PanelSection
			ref={ref}
			title={t`Last action`}
			controls={
				output && <CopyTextButton text={output} subject={t`the output`} />
			}
		>
			<div className="card card-body">
				<p className={TONES[kind]}>{message}</p>
				{hint && <p>{hint}</p>}
				<p className="muted-small">
					<Trans>at {clock}</Trans>
				</p>
				<ActionOutput output={output} />
			</div>
		</PanelSection>
	);
}
