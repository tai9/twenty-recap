import { splitTimestamps } from "./time";

/** The part of an mdast node these plugins touch. */
export interface MdNode {
  type: string;
  value?: string;
  url?: string;
  children?: MdNode[];
  position?: { start: { offset?: number }; end: { offset?: number } };
  data?: { hProperties?: Record<string, unknown> };
}

export const TIME_HREF = "#t=";
export const CHANGED_CLASS = "recap-changed";

/** Turns [12:40] in text into a link to "#t=760", which the renderer shows as a jump button. */
export function remarkTimestamps() {
  return (tree: MdNode) => linkTimes(tree);
}

function linkTimes(node: MdNode) {
  if (!node.children || node.type === "link") return;
  node.children = node.children.flatMap((child): MdNode[] => {
    if (child.type !== "text" || !child.value) {
      linkTimes(child);
      return [child];
    }
    return splitTimestamps(child.value).map((part) =>
      part.kind === "text"
        ? { type: "text", value: part.text }
        : { type: "link", url: `${TIME_HREF}${part.seconds}`, children: [{ type: "text", value: part.text }] },
    );
  });
}

export function parseTimeHref(href: string | undefined): number | null {
  if (!href?.startsWith(TIME_HREF)) return null;
  const seconds = Number(href.slice(TIME_HREF.length));
  return Number.isFinite(seconds) ? seconds : null;
}

const strip = (line: string) => line.trim().replace(/\s+/g, " ");

export function linesOf(source: string): Set<string> {
  return new Set(source.split("\n").map(strip));
}

/** Marks blocks holding a line that was not in the previous version, so an edit can be spotted. */
export function remarkMarkChanges({ source, before }: { source: string; before: ReadonlySet<string> | null }) {
  return (tree: MdNode) => {
    if (before) markChanged(tree, source, before);
  };
}

const CONTAINERS = new Set(["root", "list", "table", "blockquote"]);

function markChanged(node: MdNode, source: string, before: ReadonlySet<string>) {
  for (const child of node.children ?? []) {
    if (CONTAINERS.has(child.type)) {
      markChanged(child, source, before);
      continue;
    }
    const start = child.position?.start.offset;
    const end = child.position?.end.offset;
    if (start === undefined || end === undefined) continue;
    // Widen to whole lines: a list item's own range starts after its indent.
    const from = source.lastIndexOf("\n", start - 1) + 1;
    const changed = source.slice(from, end).split("\n").some((line) => strip(line) !== "" && !before.has(strip(line)));
    if (!changed) continue;
    child.data = { ...child.data, hProperties: { ...child.data?.hProperties, className: CHANGED_CLASS } };
  }
}
