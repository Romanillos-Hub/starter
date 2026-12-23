/**
 * Everything the app knows about the server: the session, and one typed
 * client per bounded context (one per file in api/openapi/).
 */
import type { paths as ActivitiesPaths } from "./activity";
import { session } from "./browser-session";
import { createApiClient } from "./client";
import type { paths as FilesPaths } from "./file";
import type { paths as IdentityPaths } from "./identity";
import type { paths as MembershipsPaths } from "./membership";
import type { paths as NotesPaths } from "./note";
import type { paths as OrganizationsPaths } from "./organization";
import type { paths as SignUpsPaths } from "./sign_up";
// kind:site:begin
import type { paths as SitePaths } from "./site";
// kind:site:end
import { createUploader } from "./upload";

export { session } from "./browser-session";
export { data } from "./client";
export { ApiError, isApiError, type Problem } from "./errors";
export { type Flat, flatten, flattenPage, included } from "./jsonapi";
export type { SessionState, SessionUser } from "./session";
export type { UploadRequest } from "./upload";
export { useSession } from "./useSession";

export const identityApi = createApiClient<IdentityPaths>(session);
export const notesApi = createApiClient<NotesPaths>(session);
export const filesApi = createApiClient<FilesPaths>(session);
export const organizationsApi = createApiClient<OrganizationsPaths>(session);
export const membershipsApi = createApiClient<MembershipsPaths>(session);
export const activitiesApi = createApiClient<ActivitiesPaths>(session);
export const signUpsApi = createApiClient<SignUpsPaths>(session);
// kind:site:begin
export const siteApi = createApiClient<SitePaths>(session);
// kind:site:end
/** Multipart uploads with progress, under the same token rules as the clients. */
export const upload = createUploader(session);
