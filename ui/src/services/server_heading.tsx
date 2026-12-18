import { StatusPill } from '#instances/status_pill.tsx';
import { OpenLink } from '#services/open_link.tsx';
import type { SharedServerView } from '#services/shared_servers.ts';
import { Icon } from '#shell/icons.tsx';

type ServerHeadingProps = { server: SharedServerView; titleId: string };

export function ServerHeading({
	server,
	titleId,
}: Readonly<ServerHeadingProps>) {
	const { name, image, state, memory, portsText, usageText, openUrl } = server;

	return (
		<div className="server-heading">
			<span className="server-mark">
				<Icon name="database" />
			</span>
			<div className="server-title">
				<div className="server-name">
					<h2 id={titleId}>{name}</h2>
					<span className="server-image mono" data-may-break="database">
						{image}
					</span>
				</div>
				<p className="server-facts muted-small">
					<StatusPill kind={state.kind} text={state.text} />
					{memory && <span>{memory}</span>}
					{portsText && <span className="mono">{portsText}</span>}
					<span>{usageText}</span>
				</p>
			</div>
			{openUrl && (
				<OpenLink name={name} url={openUrl} className="button button-primary" />
			)}
		</div>
	);
}
