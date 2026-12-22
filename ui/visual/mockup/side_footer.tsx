import { Trans } from '@lingui/react/macro';
import { SidebarLink, useSidebar } from '@minimalstuff/ui';

import type { Listing } from '#instances/types.ts';
import { type PageName, SERVICES_HASH } from '#route/fragment.ts';
import { Icon } from '#shell/icons.tsx';
import { LanguageSelect } from '#shell/language_select.tsx';
import { runningServerCount } from '#shell/summary.ts';
import { Counters } from '#ui/visual/mockup/counters.tsx';

type SideFooterProps = { listing: Listing | undefined; page: PageName };

/** The footer of the sidebar of the interface, unchanged. */
export function SideFooter({ listing, page }: Readonly<SideFooterProps>) {
	const { isOverlay } = useSidebar();
	const port = listing?.ui?.port;

	return (
		<div className="side-footer">
			<div className={isOverlay ? 'side-drawer-rule' : undefined}>
				<SidebarLink
					href={SERVICES_HASH}
					icon={<Icon name="database" />}
					end={<Counters running={runningServerCount(listing)} />}
					aria-current={page === 'services' ? 'page' : undefined}
				>
					<Trans>Services</Trans>
				</SidebarLink>
			</div>
			<LanguageSelect />
			{port !== undefined && (
				<div className="side-note">
					<p>
						<Trans>
							<span className="mono">ds ui</span> listens on{' '}
							<span className="mono">127.0.0.1:{port}</span>, never on the
							network.
						</Trans>
					</p>
					<p>
						<Trans>
							To stop it: <span className="mono">ds ui stop</span>
						</Trans>
					</p>
				</div>
			)}
		</div>
	);
}
