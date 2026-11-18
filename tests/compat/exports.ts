// Enumerates the named exports of a module namespace and classifies each as class, function or constant.

export type ExportKind = 'class' | 'function' | 'constant';

export interface ExportInfo {
  name: string;
  kind: ExportKind;
}

const kindOf = (value: unknown): ExportKind => {
  if (typeof value !== 'function') return 'constant';
  // Three r187 declares classes with the `class` keyword, so the source text is a reliable discriminator.
  return Function.prototype.toString.call(value).startsWith('class') ? 'class' : 'function';
};

export const listExports = (ns: Record<string, unknown>): ExportInfo[] =>
  Object.keys(ns)
    .sort()
    .map((name) => ({ name, kind: kindOf(ns[name]) }));
