import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { formatMemory } from '#format.ts';
import { rowStatusLineOf, sessionTextOf } from '#instances/instance_texts.ts';
import { StatusPill } from '#instances/status_pill.tsx';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';

export function RowStatus({ instance }: Readonly<{ instance: Instance }>) {
	const { snapshot } = usePage();
	const { pendingLabel } = useInstanceControls(instance.name);
	const status = rowStatusLineOf(instance, snapshot.read_at, pendingLabel);
	const memory = formatMemory(instance.app?.memory_bytes);
	const session = sessionTextOf(instance.sessions);

	return (
		<div className="row-status muted-small">
			<StatusPill kind={status.kind} text={status.text} />
			{instance.branch && (
				<span className="row-branch mono ellipsis" title={instance.branch}>
					{instance.branch}
				</span>
			)}
			{memory && <span className="row-memory">{memory}</span>}
			<span className="ellipsis" title={session}>
				{session}
			</span>
		</div>
	);
}
