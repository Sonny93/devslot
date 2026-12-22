import type { ComponentPropsWithRef, ReactNode } from 'react';

import type { Checkout } from '#ui/visual/mockup/inventory.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type RowContentProps = ComponentPropsWithRef<'div'> & {
	checkout: Checkout;
	heading: string;
	/** A sentence above the path. */
	status?: string;
	/** A muted sentence under the path. */
	remark?: string;
	controls?: ReactNode;
	note?: ReactNode;
};

/** The layout of an instance row, for a folder that has none. */
export function RowContent({
	checkout,
	heading,
	status,
	remark,
	controls,
	note,
	...bodyProps
}: Readonly<RowContentProps>) {
	const texts = useTexts();
	const { kind, branch, path } = checkout;
	const tagClass = kind === 'broken_link' ? 'tag tag-idle' : 'tag';

	return (
		<div {...bodyProps} className="row-body">
			<div className="row-top">
				<div className="row-main">
					<div className="row-heading">
						<span className="row-title" data-may-break="path">
							{heading}
						</span>
						<span className={tagClass}>{texts.kinds[kind]}</span>
					</div>
					<div className="row-status muted-small">
						{status && <span>{status}</span>}
						{branch && (
							<span className="mono" data-may-break="branch">
								{branch}
							</span>
						)}
						<span className="mono" data-may-break="path">
							{path}
						</span>
					</div>
					{remark && <p className="row-remark muted-small">{remark}</p>}
				</div>
				{controls && (
					<div className="row-aside row-aside-end">
						<div className="row-controls">{controls}</div>
					</div>
				)}
			</div>
			{note}
		</div>
	);
}
