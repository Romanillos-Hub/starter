import type * as React from "react";
import { Alert, AlertDescription, AlertTitle } from "./alert";
import { Button } from "./button";
import { Skeleton } from "./skeleton";

/** Every sentence a list needs, already translated. */
export interface PagedListTexts {
  loading: string;
  loadError: string;
  moreError: string;
  retry: string;
  loadMore: string;
  loadingMore: string;
}

/** The part of an infinite query a list looks at. `data` is every row loaded so far. */
interface PagedRows<T> {
  data: T[] | undefined;
  isPending: boolean;
  isError: boolean;
  isFetching: boolean;
  isFetchNextPageError: boolean;
  isFetchingNextPage: boolean;
  hasNextPage: boolean;
  refetch: () => unknown;
  fetchNextPage: () => unknown;
}

/**
 * A list read a page at a time, in all its states: loading, failed, empty
 * and present, with more to load or not. Rows already here stay on screen
 * whatever fails later. `children` draws one row, with its `key`.
 */
function PagedList<T>({
  label,
  query,
  error,
  texts,
  empty,
  children,
}: {
  label: string;
  query: PagedRows<T>;
  /** Why it failed, as a sentence. */
  error: string;
  texts: PagedListTexts;
  empty: React.ReactNode;
  children: (row: T) => React.ReactNode;
}) {
  const rows = query.data ?? [];
  const failed = query.isError && !query.isFetching;
  const moreFailed = failed && query.isFetchNextPageError;
  return (
    <section
      data-slot="paged-list"
      aria-label={label}
      aria-busy={query.isPending}
      className="flex flex-col gap-4"
    >
      {query.isPending && (
        <div className="flex flex-col gap-2">
          <span className="sr-only" role="status">
            {texts.loading}
          </span>
          <Skeleton className="h-20" />
          <Skeleton className="h-20" />
          <Skeleton className="h-20" />
        </div>
      )}
      {failed && !moreFailed && (
        <Alert tone="danger">
          <AlertTitle>{texts.loadError}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-3">
            {error}
            <Button variant="outline" size="sm" onClick={() => query.refetch()}>
              {texts.retry}
            </Button>
          </AlertDescription>
        </Alert>
      )}
      {query.data?.length === 0 && (
        <div className="flex flex-col items-center gap-4 rounded-lg border border-dashed border-border-strong p-8 text-center">
          {empty}
        </div>
      )}
      {rows.length > 0 && <ul className="flex flex-col gap-2">{rows.map(children)}</ul>}
      {moreFailed && (
        <Alert tone="danger">
          <AlertTitle>{texts.moreError}</AlertTitle>
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      {query.hasNextPage && (
        <Button
          variant="outline"
          className="self-center"
          pending={query.isFetchingNextPage}
          // Asking for more while the list is being read again would cancel that.
          disabled={query.isFetching}
          onClick={() => query.fetchNextPage()}
        >
          {query.isFetchingNextPage ? texts.loadingMore : moreFailed ? texts.retry : texts.loadMore}
        </Button>
      )}
    </section>
  );
}

export { PagedList };
