import type { Instance } from '#instances/types.ts';
import { CheckList } from '#removal/check_list.tsx';
import { PreviewContent } from '#removal/preview_content.tsx';
import { RefusalBox } from '#removal/refusal_box.tsx';
import { RemovalOutput } from '#removal/removal_output.tsx';
import type { RemovalStage } from '#removal/removal_stage.ts';
import { blockerSentence } from '#removal/sentences.ts';

type RemovalBodyProps = { stage: RemovalStage; instance: Instance };

export function RemovalBody({ stage, instance }: Readonly<RemovalBodyProps>) {
	switch (stage.id) {
		case 'loading':
			return (
				<p className="muted-small">
					Lecture de l'aperçu… Cela peut durer plus d'une minute si git est
					lent.
				</p>
			);
		case 'ready':
		case 'removing':
			return (
				<PreviewContent
					preview={stage.preview}
					notice={stage.notice}
					instance={instance}
				/>
			);
		case 'refused': {
			const rows = stage.blockers.map((blocker) => ({
				tone: 'blocked' as const,
				label: 'Bloque',
				text: blockerSentence(blocker),
			}));
			return (
				<>
					<p className="tone-bad">{stage.message}</p>
					<CheckList rows={rows} />
					<RefusalBox path={stage.path} />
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
