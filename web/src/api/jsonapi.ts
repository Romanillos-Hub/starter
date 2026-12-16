/**
 * The API speaks JSON:API (hub-backend, openapi.md); screens do not need to.
 * Everything that knows the document's shape is here: `flatten` and
 * `flattenPage` turn an answer into plain objects, and the types follow the
 * generated ones, so a field the spec does not have is still a type error.
 */
export const MEDIA_TYPE = "application/vnd.api+json";

interface Identifier {
  type: string;
  id: string;
}

interface Resource extends Identifier {
  attributes: object;
  relationships?: object;
}

/** `owner` becomes `ownerId`; a relationship to many, `tag`, becomes `tagIds`. */
type RelationshipIds<R> = {
  [K in keyof R & string as R[K] extends { data: readonly unknown[] } ? `${K}Ids` : `${K}Id`]: R[K] extends {
    data: readonly { id: infer Id }[];
  }
    ? Id[]
    : R[K] extends { data: infer One }
      ? One extends { id: infer Id }
        ? Id
        : null
      : never;
};

/** A resource as the app uses it: its id, its attributes, and the ids of what it refers to. */
export type Flat<T extends Resource> = { [K in "id"]: T["id"] } & T["attributes"] &
  RelationshipIds<NonNullable<T["relationships"]>>;

export function flatten<T extends Resource>(document: { data: T }): Flat<T> {
  return flat(document.data);
}

/** One page of a list, and what to send as `page[after]` to get the next one. */
export interface FlatPage<T extends Resource> {
  items: Flat<T>[];
  next: string | undefined;
}

export function flattenPage<T extends Resource>(document: {
  data: T[];
  links: { next: string | null };
}): FlatPage<T> {
  const { next } = document.links;
  const query = next?.split("?")[1];
  return {
    items: document.data.map(flat),
    next: new URLSearchParams(query).get("page[after]") ?? undefined,
  };
}

function flat<T extends Resource>({ id, attributes, relationships = {} }: T): Flat<T> {
  const ids = Object.entries(relationships as Record<string, { data: Identifier | Identifier[] | null }>).map(
    ([name, { data }]) =>
      Array.isArray(data) ? [`${name}Ids`, data.map((one) => one.id)] : [`${name}Id`, data?.id ?? null],
  );
  return { id, ...attributes, ...Object.fromEntries(ids) } as Flat<T>;
}
