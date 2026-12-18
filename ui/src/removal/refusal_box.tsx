import { Trans } from '@lingui/react/macro';

import { terminalCommandOf } from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

const TerminalPreview = ({ path }: Readonly<{ path: string }>) => (
	<p>
		<Trans>The same preview in a terminal:</Trans>{' '}
		<code className="mono" data-may-break="path">
			{terminalCommandOf(path)}
		</code>
	</p>
);

export const RefusalBox = ({ path }: Readonly<{ path: string }>) => (
	<div className="refusal-box">
		<Icon name="failed" />
		<div>
			<p className="refusal-title">
				<Trans>devslot would refuse this removal</Trans>
			</p>
			<p>
				<Trans>Fix the cause in the worktree, then come back.</Trans>
			</p>
			{path && <TerminalPreview path={path} />}
		</div>
	</div>
);
