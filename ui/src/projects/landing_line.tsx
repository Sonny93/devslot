import { Trans } from '@lingui/react/macro';

import {
	baseText,
	isPushed,
	landingDateText,
	remoteBranchText,
} from '#projects/landing.ts';
import type { Landing } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

export function LandingLine({ landing }: Readonly<{ landing: Landing }>) {
	const reachedRemote = isPushed(landing.base);
	const base = baseText(landing.base);
	const remote = reachedRemote ? remoteBranchText(landing.remote_branch) : '';
	const { branch, target } = landing;
	const date = landingDateText(landing.date);

	return (
		<p className="landing muted-small">
			{!reachedRemote && (
				<span className="tone-warn landing-mark">
					<Icon name="foreign" />
				</span>
			)}
			<Trans>
				Last landing:{' '}
				<span className="mono" data-may-break="branch">
					{branch}
				</span>{' '}
				to <span className="mono">{target}</span>,
			</Trans>{' '}
			<span className={reachedRemote ? undefined : 'tone-warn'}>{base}</span>
			{remote && `, ${remote}`}, <Trans>on {date}</Trans>
		</p>
	);
}
