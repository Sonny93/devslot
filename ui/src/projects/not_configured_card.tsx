import { Trans } from '@lingui/react/macro';

import { CommandBox } from '#projects/command_box.tsx';
import type { Project } from '#projects/types.ts';
import { shellWord } from '#removal/sentences.ts';

export function NotConfiguredCard({ project }: Readonly<{ project: Project }>) {
	return (
		<div className="card setup-card">
			<p>
				<Trans>devslot is not configured here yet. In a terminal:</Trans>
			</p>
			<CommandBox
				command={`cd ${shellWord(project.path)} && ds init`}
				name={project.name}
			/>
			<p className="muted-small">
				<Trans>
					ds init suggests the configuration, ds doctor says what is missing.
				</Trans>
			</p>
		</div>
	);
}
