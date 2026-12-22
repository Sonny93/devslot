import { Icon } from '#shell/icons.tsx';
import type { Landing } from '#ui/visual/mockup/inventory.ts';
import { type Texts, useTexts } from '#ui/visual/mockup/texts.ts';

const WORD_WITH_REASON = /^([a-z-]+)(?:\(([a-z-]+)\))?$/;

/** `kept(network)` of `docs/worktrees.md`, as the word and its reason. */
function partsOf(word: string) {
	const [, outcome = word, reason] = WORD_WITH_REASON.exec(word) ?? [];
	return { outcome, reason };
}

function withReason(texts: Texts, text: string, reason: string | undefined) {
	return reason ? `${text} (${texts.reasons[reason] ?? reason})` : text;
}

function remoteText(texts: Texts, word: string): string {
	const { outcome, reason } = partsOf(word);
	if (outcome === 'deleted') return texts.remoteDeleted;
	return outcome === 'kept' ? withReason(texts, texts.remoteKept, reason) : '';
}

function dateText(locale: string, date: string): string {
	return new Intl.DateTimeFormat(locale, {
		day: 'numeric',
		month: 'short',
		timeZone: 'UTC',
	}).format(new Date(date));
}

export function LandingLine({ landing }: Readonly<{ landing: Landing }>) {
	const texts = useTexts();
	const base = partsOf(landing.base);
	const isPushed = base.outcome === 'pushed';
	const remote = isPushed ? remoteText(texts, landing.remote_branch) : '';
	const date = `${texts.landedOn} ${dateText(texts.locale, landing.date)}`;
	const end = date.endsWith('.') ? '' : '.';

	return (
		<p className="landing muted-small">
			{!isPushed && (
				<span className="tone-warn landing-mark">
					<Icon name="foreign" />
				</span>
			)}
			{texts.lastLanding}{' '}
			<span className="mono" data-may-break="branch">
				{landing.branch}
			</span>{' '}
			{texts.towards} <span className="mono">{landing.target}</span>,{' '}
			{isPushed ? (
				texts.pushed
			) : (
				<span className="tone-warn">
					{withReason(texts, texts.notPushed, base.reason)}
				</span>
			)}
			{remote && `, ${remote}`}, {date}
			{end}
		</p>
	);
}
