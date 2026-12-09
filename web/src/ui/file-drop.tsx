import { UploadIcon } from "lucide-react";
import * as React from "react";
import { Button } from "./button";
import { cn } from "./cn";

/**
 * Where a person gives a file: dropped onto the area, or chosen with the
 * button (the keyboard and screen-reader path). The native file input is
 * in the markup, visually hidden and labelled, so the browser's own picker
 * and automated tests both work; the area only adds drag and drop.
 *
 * Text arrives as props (the kit holds no copy). `onFiles` gets the chosen
 * files; checking them is the caller's job (the server is the judge).
 */
function FileDrop({
  id,
  label,
  hint,
  buttonLabel,
  onFiles,
  disabled,
  invalid,
  multiple,
  accept,
  className,
}: {
  /** The id of the input, for a `FieldLabel htmlFor` elsewhere or tests. */
  id: string;
  /** What to do, e.g. "Arrastra un archivo aquí". Also names the input. */
  label: string;
  /** A line under it, e.g. the size limit. */
  hint?: React.ReactNode;
  buttonLabel: string;
  onFiles: (files: File[]) => void;
  disabled?: boolean;
  invalid?: boolean;
  multiple?: boolean;
  accept?: string;
  className?: string;
}) {
  const input = React.useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = React.useState(false);
  const hintId = `${id}-hint`;

  const take = (list: FileList | null) => {
    const files = Array.from(list ?? []);
    if (files.length > 0) onFiles(multiple ? files : files.slice(0, 1));
  };

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: drop target only; the button and the input are the accessible way in.
    <div
      data-slot="file-drop"
      data-dragging={dragging || undefined}
      data-invalid={invalid || undefined}
      aria-disabled={disabled || undefined}
      className={cn(
        "flex flex-col items-center gap-3 rounded-lg border-2 border-dashed border-border-strong bg-surface p-8 text-center transition-colors duration-fast data-[dragging]:border-primary data-[dragging]:bg-accent-subtle data-[invalid]:border-danger aria-disabled:opacity-50",
        className,
      )}
      onDragOver={(event) => {
        if (disabled) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "copy";
        setDragging(true);
      }}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDragging(false);
      }}
      onDrop={(event) => {
        event.preventDefault();
        setDragging(false);
        if (!disabled) take(event.dataTransfer.files);
      }}
    >
      <UploadIcon aria-hidden="true" className="size-8 text-text-muted" />
      <label htmlFor={id} className="font-medium">
        {label}
      </label>
      {hint && (
        <p id={hintId} className="text-sm text-text-muted">
          {hint}
        </p>
      )}
      <input
        ref={input}
        id={id}
        type="file"
        className="sr-only"
        tabIndex={-1}
        multiple={multiple}
        accept={accept}
        disabled={disabled}
        aria-describedby={hint ? hintId : undefined}
        aria-invalid={invalid || undefined}
        onChange={(event) => {
          take(event.currentTarget.files);
          // The same file chosen twice in a row still fires a change.
          event.currentTarget.value = "";
        }}
      />
      <Button type="button" variant="outline" disabled={disabled} onClick={() => input.current?.click()}>
        {buttonLabel}
      </Button>
    </div>
  );
}

export { FileDrop };
