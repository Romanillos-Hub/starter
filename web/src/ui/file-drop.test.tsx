import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { FileDrop } from "./file-drop";

const file = (name: string) => new File(["x"], name, { type: "text/plain" });

test("a file chosen with the picker is handed over, and the input is named by its label", async () => {
  const onFiles = vi.fn();
  render(<FileDrop id="f" label="Arrastra un archivo" buttonLabel="Elegir archivo" onFiles={onFiles} />);

  await userEvent.upload(screen.getByLabelText("Arrastra un archivo"), file("a.txt"));
  expect(onFiles).toHaveBeenCalledWith([expect.objectContaining({ name: "a.txt" })]);
  expect(screen.getByRole("button", { name: "Elegir archivo" })).toBeEnabled();
});

test("a dropped file is handed over; only the first unless multiple", () => {
  const onFiles = vi.fn();
  const { container } = render(<FileDrop id="f" label="Suelta" buttonLabel="Elegir" onFiles={onFiles} />);
  const zone = container.querySelector('[data-slot="file-drop"]') as HTMLElement;

  fireEvent.dragOver(zone, { dataTransfer: { files: [], dropEffect: "none" } });
  expect(zone).toHaveAttribute("data-dragging");
  fireEvent.drop(zone, { dataTransfer: { files: [file("a.txt"), file("b.txt")] } });
  expect(zone).not.toHaveAttribute("data-dragging");
  expect(onFiles).toHaveBeenCalledWith([expect.objectContaining({ name: "a.txt" })]);
});

test("disabled, nothing is taken", () => {
  const onFiles = vi.fn();
  const { container } = render(
    <FileDrop id="f" label="Suelta" buttonLabel="Elegir" onFiles={onFiles} disabled />,
  );
  fireEvent.drop(container.querySelector('[data-slot="file-drop"]') as HTMLElement, {
    dataTransfer: { files: [file("a.txt")] },
  });
  expect(onFiles).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Elegir" })).toBeDisabled();
});
