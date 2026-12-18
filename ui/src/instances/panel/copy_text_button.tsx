import { CopyButton } from '@minimalstuff/ui';

import { reportCopyFailure } from '#actions/copy_path.ts';

type CopyTextButtonProps = {
	text: string;
	/** What is copied, for screen readers: « le chemin ». */
	subject: string;
};

export function CopyTextButton({
	text,
	subject,
}: Readonly<CopyTextButtonProps>) {
	return (
		<CopyButton value={text} onError={reportCopyFailure}>
			{({ copied, copy }) => (
				<button
					type="button"
					className="button button-link"
					onClick={() => void copy()}
				>
					{copied ? 'Copié' : 'Copier'}
					<span className="visually-hidden"> {subject}</span>
				</button>
			)}
		</CopyButton>
	);
}
