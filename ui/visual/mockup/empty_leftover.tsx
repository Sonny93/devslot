import { type Checkout, folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { openLeftoverWindow } from '#ui/visual/mockup/open_leftover_window.tsx';
import { RowContent } from '#ui/visual/mockup/row_content.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type EmptyLeftoverProps = {
	checkout: Checkout;
	project: string;
	machine: string;
};

export function EmptyLeftover({
	checkout,
	project,
	machine,
}: Readonly<EmptyLeftoverProps>) {
	const texts = useTexts();
	const name = folderNameOf(checkout.path);
	const open = () => openLeftoverWindow({ checkout, project, machine });

	return (
		<RowContent
			checkout={checkout}
			heading={name}
			status={texts.emptyLeftover}
			controls={
				<button
					type="button"
					className="button"
					data-leftover={checkout.id}
					onClick={open}
				>
					{texts.removeLeftover}
					<span className="visually-hidden"> {name}</span>
				</button>
			}
		/>
	);
}
