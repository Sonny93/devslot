import { Trans, useLingui } from '@lingui/react/macro';

import type { OpenTarget } from '#actions/availability.ts';

type OpenLinkProps = {
	name: string;
	target: OpenTarget;
	linkRef: (node: HTMLElement | null) => void;
};

/** A Tunneler link hands over to the desktop app: no new tab for it. */
export function OpenLink({ name, target, linkRef }: Readonly<OpenLinkProps>) {
	const { t } = useLingui();
	const newTab = target.isTunneler
		? {}
		: { target: '_blank', rel: 'noopener noreferrer' };

	return (
		<a
			ref={linkRef}
			className="button button-primary"
			href={target.href}
			aria-label={t`Open ${name}`}
			{...newTab}
		>
			<Trans>Open</Trans>
		</a>
	);
}
