import { Icon } from '#shell/icons.tsx';

type OpenLinkProps = { name: string; url: string; className: string };

export const OpenLink = ({ name, url, className }: Readonly<OpenLinkProps>) => (
	<a
		className={className}
		href={url}
		target="_blank"
		rel="noopener noreferrer"
		aria-label={`Ouvrir ${name} (nouvel onglet)`}
		data-single-line=""
	>
		Ouvrir {name}
		<Icon name="external" />
	</a>
);
