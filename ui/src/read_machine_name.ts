/** The machine name carried by an answer of `/api/state`, when it has one. */
export function readMachineName(answer: unknown): string | null {
	if (!isRecord(answer) || !isRecord(answer.result)) return null;
	const { machine } = answer.result;
	return typeof machine === 'string' && machine !== '' ? machine : null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}
