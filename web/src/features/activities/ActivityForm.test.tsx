import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, test, vi } from "vitest";
import { ApiError } from "@/api";
import { type Membership, organizationKeys } from "@/api/organizations";
import i18n from "@/i18n";
import { fromLocalInput } from "@/lib/format";
import { ActivityForm } from "./ActivityForm";
import type { ActivityInput } from "./queries";

beforeAll(() => i18n.changeLanguage("es"));

const ORG = "org_2HtQUwPKVvfDfZquL3oTVM";
const BEA = { id: "mbr_bea", email: "bea@example.org" } as Membership;
const planned: ActivityInput = {
  title: "Excursión",
  startsAt: fromLocalInput("2027-05-03T10:00"),
  endsAt: fromLocalInput("2027-05-03T14:00"),
  places: 12,
  leader: BEA.id,
};

/** `members`: who the cache already has; nobody is asked over the network. */
function renderForm({
  initial,
  members = [BEA],
  onSubmit = vi.fn(async () => {}),
}: {
  initial?: ActivityInput;
  members?: Membership[];
  onSubmit?: (activity: ActivityInput, changed: Partial<ActivityInput>) => Promise<void>;
}) {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY } } });
  client.setQueryData(organizationKeys.members(ORG), {
    pages: [{ items: members, next: undefined }],
    pageParams: [undefined],
  });
  render(
    <QueryClientProvider client={client}>
      <ActivityForm
        organization={ORG}
        {...(initial && { initial })}
        submitLabel="Guardar"
        onSubmit={onSubmit}
        cancel={null}
      />
    </QueryClientProvider>,
  );
  return { user: userEvent.setup(), onSubmit };
}

test("an end before the start is stopped before any request, with the server's own sentence", async () => {
  const { user, onSubmit } = renderForm({ initial: planned });
  await user.clear(screen.getByLabelText("Acaba"));
  await user.type(screen.getByLabelText("Acaba"), "2027-05-03T09:00");
  await user.click(screen.getByRole("button", { name: "Guardar" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Tiene que acabar después de empezar.");
  expect(onSubmit).not.toHaveBeenCalled();
});

test("emptying the end and the leader says null, and only what was touched counts as changed", async () => {
  const { user, onSubmit } = renderForm({ initial: planned });
  expect(screen.getByLabelText("Responsable")).toHaveValue(BEA.id);
  await user.clear(screen.getByLabelText("Acaba"));
  await user.selectOptions(screen.getByLabelText("Responsable"), "Nadie");
  await user.click(screen.getByRole("button", { name: "Guardar" }));
  expect(onSubmit).toHaveBeenCalledWith(
    { ...planned, endsAt: null, leader: null },
    { endsAt: null, leader: null },
  );
});

test("a leader who is not in the options is not taken away by editing something else", async () => {
  const { user, onSubmit } = renderForm({ initial: planned, members: [] });
  await user.type(screen.getByLabelText("Título"), " larga");
  await user.click(screen.getByRole("button", { name: "Guardar" }));
  expect(onSubmit).toHaveBeenCalledWith(expect.anything(), { title: "Excursión larga" });
});

test("a refused relationship lands on its field, like an attribute", async () => {
  const onSubmit = vi.fn(async () => {
    throw new ApiError(400, [{ slug: "activity-leader-unknown", params: {}, attribute: "leader" }]);
  });
  const { user } = renderForm({ initial: planned, onSubmit });
  await user.click(screen.getByRole("button", { name: "Guardar" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Esa persona no está en la organización.");
  expect(screen.getByLabelText("Responsable")).toHaveAttribute("aria-invalid", "true");
});
