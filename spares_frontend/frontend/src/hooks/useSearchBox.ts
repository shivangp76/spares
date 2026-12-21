import { useEffect, useRef, useState } from "react";

/**
 * The text of a page's search box, which follows `searched`, the search in the URL, when something
 * else changes it, e.g. going back. A search from the box itself reaches the URL a moment later (the
 * router changes it in a transition), so the page passes it to `submit`, and what is typed
 * meanwhile stays. So it does when the page only fetches its results again.
 */
export function useSearchBox(searched: string): {
  query: string;
  setQuery: (query: string) => void;
  submit: (query: string) => void;
} {
  const [query, setQuery] = useState(searched);
  // The search the box last showed or sent
  const followed = useRef(searched);

  useEffect(() => {
    if (searched === followed.current) return;
    followed.current = searched;
    setQuery(searched);
  }, [searched]);

  function submit(q: string) {
    followed.current = q;
    setQuery(q);
  }

  return { query, setQuery, submit };
}
