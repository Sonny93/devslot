interface Window {
	/** Set by the capture script before the page runs. */
	__CAPTURE__?: boolean;
	__PARTIAL__?: boolean;
	__layoutDefects?: () => string[];
}
