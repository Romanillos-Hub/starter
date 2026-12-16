import { expect, expectTypeOf, test } from "vitest";
import { type Flat, flatten, flattenPage, included } from "./jsonapi";

interface Tour {
  type: "tours";
  id: string;
  attributes: { title: string; seats: number };
  relationships: {
    owner: { data: { type: "users"; id: string } };
    substitute: { data: { type: "users"; id: string } | null };
    tag: { data: { type: "tags"; id: string }[] };
  };
}

const tour: Tour = {
  type: "tours",
  id: "tour_1",
  attributes: { title: "El río", seats: 8 },
  relationships: {
    owner: { data: { type: "users", id: "user_1" } },
    substitute: { data: null },
    tag: { data: [{ type: "tags", id: "tag_1" }] },
  },
};

test("a resource becomes one plain object, with the ids of what it refers to", () => {
  const flat = flatten({ data: tour });
  expect(flat).toEqual({
    id: "tour_1",
    title: "El río",
    seats: 8,
    ownerId: "user_1",
    substituteId: null,
    tagIds: ["tag_1"],
  });
  expectTypeOf(flat).toEqualTypeOf<Flat<Tour>>();
  expectTypeOf(flat.ownerId).toEqualTypeOf<string>();
  expectTypeOf(flat.substituteId).toEqualTypeOf<string | null>();
  expectTypeOf(flat.tagIds).toEqualTypeOf<string[]>();
});

test("a resource without relationships is its id and its attributes", () => {
  const site = { type: "sites", id: "site", attributes: { url: "https://example.org" } };
  expect(flatten({ data: site })).toEqual({ id: "site", url: "https://example.org" });
});

test("a page says where the next one starts, or that it is the last", () => {
  const next = "/api/tours?page%5Bsize%5D=50&page%5Bafter%5D=abc";
  expect(flattenPage({ data: [tour], links: { next } })).toMatchObject({
    items: [{ id: "tour_1" }],
    next: "abc",
  });
  expect(flattenPage({ data: [], links: { next: null } })).toEqual({ items: [], next: undefined });
});

test("what an include brought is found by its kind and its id", () => {
  const person = { type: "users" as const, id: "user_1", attributes: { email: "ana@example.org" } };
  const tours = included({ included: [tour, person] }, "tours");
  expect([...tours.keys()]).toEqual(["tour_1"]);
  expectTypeOf(tours).toEqualTypeOf<Map<string, Flat<Tour>>>();
  expect(included({ included: [tour, person] }, "users").get("user_1")?.email).toBe("ana@example.org");
  // Nobody asked for it, or it is gone: there is nothing, and nothing breaks.
  expect(included<Tour, "tours">({}, "tours").get("tour_1")).toBeUndefined();
});
