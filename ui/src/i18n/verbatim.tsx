/**
 * A text of `ds` or of a repository, to pass into `<Trans>`: it reads the tags
 * of a bare string as markup, so a branch named `a<b>x</b>` would lose them.
 */
export const verbatim = (text: string) => <>{text}</>;
