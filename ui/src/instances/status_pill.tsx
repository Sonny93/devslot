import { Spinner } from '@minimalstuff/ui';

import type { AppStatus } from '#instances/instances.ts';
import { Icon, type IconName } from '#shell/icons.tsx';

/** A look without an icon is a state in transition: it shows the spinner. */
type Look = { icon?: IconName; tone: string };

const LOOKS: Record<AppStatus['kind'], Look> = {
	running: { icon: 'running', tone: 'tone-ok' },
	stopped: { icon: 'stopped', tone: 'tone-off' },
	none: { icon: 'info', tone: 'tone-off' },
	unknown: { icon: 'info', tone: 'tone-off' },
	failed: { icon: 'failed', tone: 'tone-bad' },
	foreign: { icon: 'foreign', tone: 'tone-warn' },
	gone: { icon: 'foreign', tone: 'tone-warn' },
	starting: { tone: 'tone-info' },
	stopping: { tone: 'tone-info' },
	pending: { tone: 'tone-info' },
};

/** A state as an icon and words, never as a colour alone. */
export function StatusPill({
	kind,
	text,
}: Readonly<{ kind: AppStatus['kind']; text: string }>) {
	const { icon, tone } = LOOKS[kind];

	return (
		<span className={`status-pill ${tone}`}>
			{icon ? (
				<Icon name={icon} />
			) : (
				<Spinner decorative shape="ring" iconClassName="status-spinner" />
			)}
			{text}
		</span>
	);
}
