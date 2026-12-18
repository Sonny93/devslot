import { Trans, useLingui } from '@lingui/react/macro';

type OpenLinkProps = { name: string; url: string; className: string };

export function OpenLink({ name, url, className }: Readonly<OpenLinkProps>) {
	const { t } = useLingui();

	return (
		<a
			className={className}
			href={url}
			target="_blank"
			rel="noopener noreferrer"
			aria-label={t`Open ${name} (new tab)`}
			data-single-line=""
		>
			<Trans>Open {name}</Trans>
		</a>
	);
}
