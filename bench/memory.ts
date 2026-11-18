// Process-tree memory on Linux: proportional set size (PSS) of a process and all its descendants, from /proc.
import { readdirSync, readFileSync } from 'node:fs';

/** pid -> parent pid for every visible process. */
const parents = (): Map<number, number> => {
  const out = new Map<number, number>();
  for (const name of readdirSync('/proc')) {
    if (!/^\d+$/.test(name)) continue;
    try {
      // Field 4 of /proc/pid/stat, after the parenthesised command name (which may itself contain spaces or parens).
      const stat = readFileSync(`/proc/${name}/stat`, 'utf8');
      const ppid = Number(stat.slice(stat.lastIndexOf(')') + 2).split(' ')[1]);
      out.set(Number(name), ppid);
    } catch {
      // The process exited while we were listing.
    }
  }
  return out;
};

const pssKb = (pid: number): number => {
  try {
    const m = /^Pss:\s+(\d+) kB$/m.exec(readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8'));
    return m ? Number(m[1]) : 0;
  } catch {
    return 0;
  }
};

/** Total PSS in bytes of `root` and its descendants, or null where /proc is unavailable (non-Linux). */
export const treePssBytes = (root: number): number | null => {
  let map: Map<number, number>;
  try {
    map = parents();
  } catch {
    return null;
  }
  const tree = new Set([root]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const [pid, ppid] of map) {
      if (!tree.has(pid) && tree.has(ppid)) { tree.add(pid); grew = true; }
    }
  }
  let kb = 0;
  for (const pid of tree) kb += pssKb(pid);
  return kb * 1024;
};
