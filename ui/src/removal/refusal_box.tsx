import { terminalCommandOf } from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

const TerminalPreview = ({ path }: Readonly<{ path: string }>) => (
	<p>
		Le même aperçu dans un terminal :{' '}
		<code className="mono" data-may-break="path">
			{terminalCommandOf(path)}
		</code>
	</p>
);

export const RefusalBox = ({ path }: Readonly<{ path: string }>) => (
	<div className="refusal-box">
		<Icon name="failed" />
		<div>
			<p className="refusal-title">devslot refuserait cette suppression</p>
			<p>Régler la cause dans le worktree, puis revenir.</p>
			{path && <TerminalPreview path={path} />}
		</div>
	</div>
);
