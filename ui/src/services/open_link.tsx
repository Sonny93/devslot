import { Trans, useLingui } from '@lingui/react/macro';

import { verbatim } from '#i18n/verbatim.tsx';

type OpenLinkProps = { name: string; url: string; className: string };

export function OpenLink({
	name: serviceName,
	url,
	className,
}: Readonly<OpenLinkProps>) {
	const { t } = useLingui();
	const name = verbatim(serviceName);

	return (
		<a
			className={className}
			href={url}
			target="_blank"
			rel="noopener noreferrer"
			aria-label={t`Open ${serviceName} (new tab)`}
			data-single-line=""
		>
			<Trans>Open {name}</Trans>
		</a>
	);
}
