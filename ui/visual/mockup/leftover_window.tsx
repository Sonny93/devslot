import { ModalFooter, toast } from '@minimalstuff/ui';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';

import { postRemoval } from '#api.ts';
import { CheckList } from '#removal/check_list.tsx';
import { Icon } from '#shell/icons.tsx';
import { STATE_KEY } from '#state/state_query.ts';
import { type Checkout, folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { LeftoverFooter } from '#ui/visual/mockup/leftover_footer.tsx';
import { leftoverRows } from '#ui/visual/mockup/leftover_rows.ts';
import { LEFTOVER_PREVIEWS } from '#ui/visual/mockup/removal_previews.ts';
import { TakeBackBox } from '#ui/visual/mockup/take_back_box.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type LeftoverWindowProps = {
	checkout: Checkout;
	project: string;
	machine: string;
	close: () => void;
};

export function LeftoverWindow({
	checkout,
	project,
	machine,
	close,
}: Readonly<LeftoverWindowProps>) {
	const texts = useTexts();
	const client = useQueryClient();
	const [isRemoving, setIsRemoving] = useState(false);
	const name = folderNameOf(checkout.path);
	const preview = LEFTOVER_PREVIEWS[name] ?? { is_removable: false };

	const confirm = async () => {
		if (isRemoving) return;
		setIsRemoving(true);
		await postRemoval(checkout.id, '');
		close();
		toast.success(texts.removed(name), { id: name });
		await client.invalidateQueries({ queryKey: STATE_KEY });
	};

	return (
		<div className="removal">
			<div className="removal-heading">
				<span className="removal-mark">
					<Icon name="trash" />
				</span>
				<div className="removal-title">
					<h2 data-may-break="instance-title">{texts.leftoverTitle(name)}</h2>
					<p className="muted-small">
						{texts.leftoverProject(project, machine)}
					</p>
					<p className="muted-small mono" data-may-break="path">
						{checkout.path}
					</p>
				</div>
			</div>
			<CheckList rows={leftoverRows(texts, preview)} />
			{preview.is_removable ? (
				<p className="removal-summary">{texts.onlyListed}</p>
			) : (
				<TakeBackBox path={checkout.path} />
			)}
			<ModalFooter>
				<LeftoverFooter
					isRemovable={preview.is_removable}
					isRemoving={isRemoving}
					onClose={close}
					onConfirm={() => void confirm()}
				/>
			</ModalFooter>
		</div>
	);
}
