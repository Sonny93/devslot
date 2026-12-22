import { t } from '@lingui/core/macro';
import { Trans } from '@lingui/react/macro';

import { CheckList } from '#removal/check_list.tsx';
import { PreviewContent } from '#removal/preview_content.tsx';
import { RefusalBox } from '#removal/refusal_box.tsx';
import { RemovalOutput } from '#removal/removal_output.tsx';
import type { RemovalStage } from '#removal/removal_stage.ts';
import type { RemovalSubject } from '#removal/removal_subject.ts';
import { blockerSentence } from '#removal/sentences.ts';

type RemovalBodyProps = { stage: RemovalStage; subject: RemovalSubject };

export function RemovalBody({ stage, subject }: Readonly<RemovalBodyProps>) {
	switch (stage.id) {
		case 'loading':
			return (
				<p className="muted-small">
					<Trans>
						Reading the preview… It can take more than a minute if git is slow.
					</Trans>
				</p>
			);
		case 'ready':
		case 'removing':
			return (
				<PreviewContent
					preview={stage.preview}
					notice={stage.notice}
					subject={subject}
				/>
			);
		case 'refused': {
			const rows = stage.blockers.map((blocker) => ({
				tone: 'blocked' as const,
				label: t`Blocks`,
				text: blockerSentence(blocker),
			}));
			return (
				<>
					<p className="tone-bad">{stage.message}</p>
					<CheckList rows={rows} />
					<RefusalBox
						path={stage.path}
						subject={subject}
						blockers={stage.blockers}
					/>
				</>
			);
		}
		case 'error':
		case 'ended':
			return (
				<>
					<p className="tone-bad">{stage.message}</p>
					{stage.output && <RemovalOutput output={stage.output} />}
				</>
			);
	}
}
