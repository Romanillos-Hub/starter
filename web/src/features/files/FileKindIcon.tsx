import { FileIcon, FileImageIcon, FileTextIcon, FileTypeIcon } from "lucide-react";
import { kindOf } from "./queries";

const ICONS = { image: FileImageIcon, pdf: FileTypeIcon, text: FileTextIcon, other: FileIcon };

export function FileKindIcon({ contentType, className }: { contentType: string; className?: string }) {
  const Icon = ICONS[kindOf(contentType)];
  return <Icon aria-hidden="true" className={className} />;
}
