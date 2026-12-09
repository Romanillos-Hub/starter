/**
 * Everything the app knows about the server: the session, and one typed
 * client per bounded context (one per file in api/openapi/).
 */
import { session } from "./browser-session";
import { createApiClient } from "./client";
import type { paths as FilesPaths } from "./files";
import type { paths as IdentityPaths } from "./identity";
import type { paths as NotesPaths } from "./notes";
import type { paths as SitePaths } from "./site";
import { createUploader } from "./upload";

export { session } from "./browser-session";
export { data } from "./client";
export { ApiError, isApiError } from "./errors";
export type { SessionState, SessionUser } from "./session";
export type { UploadRequest, UploadResult } from "./upload";
export { useSession } from "./useSession";

export const identityApi = createApiClient<IdentityPaths>(session);
export const notesApi = createApiClient<NotesPaths>(session);
export const filesApi = createApiClient<FilesPaths>(session);
export const siteApi = createApiClient<SitePaths>(session);
/** Multipart uploads with progress, under the same token rules as the clients. */
export const upload = createUploader(session);
