import { Trans } from '@lingui/react/macro';

import type { Project } from '#projects/types.ts';
import { Icon } from '#shell/icons.tsx';

/** In the heading of a page and of a group. */
export function StateTag({ state }: Readonly<{ state: Project['state'] }>) {
	if (state === null) return null;
	return state === 'ready' ? (
		<span className="tag state-tag tone-ok">
			<Icon name="running" />
			<Trans context="project">ready</Trans>
		</span>
	) : (
		<span className="tag state-tag tag-idle">
			<Trans>to configure</Trans>
		</span>
	);
}

/** In an entry of the project column. */
export function SideState({ state }: Readonly<{ state: Project['state'] }>) {
	if (state === null) return null;
	return state === 'ready' ? (
		<span className="side-state">
			<Trans context="project">ready</Trans>
		</span>
	) : (
		<span className="side-state tone-warn">
			<Trans>to configure</Trans>
		</span>
	);
}
