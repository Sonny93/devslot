import { Trans, useLingui } from '@lingui/react/macro';
import { IconButton, Popover } from '@minimalstuff/ui';

import { Icon } from '#shell/icons.tsx';

/** What tells the three groups of the project column apart. */
export function ProjectsHelp() {
	const { t } = useLingui();

	return (
		<Popover
			aria-label={t`The groups of the column`}
			panelClassName="side-help"
			trigger={
				<IconButton
					size="xs"
					variant="ghost"
					aria-label={t`Explain the groups of projects`}
					icon={<Icon name="info" />}
				/>
			}
		>
			<dl>
				<dt>
					<Trans>Projects</Trans>
				</dt>
				<dd>
					<Trans>
						Set up for devslot, or with folders: worktrees, clones, leftovers or
						broken links.
					</Trans>
				</dd>
				<dt>
					<Trans>Projects to configure</Trans>
				</dt>
				<dd>
					<Trans>
						They show an app (a compose file, or a dev or start script) but have
						no devslot.toml, and no folder. Their page gives the command to set
						them up.
					</Trans>
				</dd>
				<dt>
					<Trans>Other repositories</Trans>
				</dt>
				<dd>
					<Trans>
						No app to launch found and no folder: there is nothing to open. To
						add one, run <span className="mono">ds init --run '…'</span> in it.
					</Trans>
				</dd>
			</dl>
		</Popover>
	);
}
