import { useCallback, useEffect, useRef, useState } from "react";

/**
 * A saved list that shows each change at once and saves a moment later, so typing never waits for
 * the disk. `save(base, mine)` stores the changes made since `base` and returns the list as it is
 * now, other NexProbe windows' changes included.
 */
export function useSavedList<T>(save: (base: T[], mine: T[]) => Promise<T[]>) {
  const [list, setList] = useState<T[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const base = useRef<T[]>([]);
  const mine = useRef<T[]>(base.current);
  const timer = useRef(0);
  const queue = useRef<Promise<void>>(Promise.resolve());

  /** The list as loaded from disk. */
  const load = useCallback((fresh: T[]) => {
    base.current = fresh;
    mine.current = fresh;
    setList(fresh);
  }, []);

  /** Saves what is waiting, after any save still running. */
  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    queue.current = queue.current.then(async () => {
      const sent = mine.current;
      if (sent === base.current) return;
      try {
        const now = await save(base.current, sent);
        setProblem(null);
        // Typed on while it was saving: keep that, and save it as a change to what was just sent.
        if (mine.current !== sent) base.current = sent;
        else {
          base.current = now;
          mine.current = now;
          setList(now);
        }
      } catch (e) {
        setProblem(`Not saved yet: ${e}`);
      }
    });
    return queue.current;
  }, [save]);

  const change = useCallback(
    (next: T[]) => {
      mine.current = next;
      setList(next);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => void flush(), 400);
    },
    [flush],
  );

  // Closing the window saves what is still waiting.
  useEffect(() => {
    const leave = () => void flush();
    window.addEventListener("pagehide", leave);
    return () => {
      window.removeEventListener("pagehide", leave);
      leave();
    };
  }, [flush]);

  return { list, problem, load, change, flush };
}
